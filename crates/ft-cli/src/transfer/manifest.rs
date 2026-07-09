use anyhow::{bail, Context};
use ft_proto::{FileEntry, TransferManifest, DEFAULT_CHUNK_SIZE, PROTOCOL_VERSION};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct LocalFile {
    pub source_path: PathBuf,
    pub relative_path: String,
    pub size: u64,
}

pub fn collect_files(paths: &[PathBuf]) -> anyhow::Result<Vec<LocalFile>> {
    let mut files = Vec::new();
    for input in paths {
        let metadata = fs::metadata(input)
            .with_context(|| format!("cannot read metadata for {}", input.display()))?;
        if metadata.is_file() {
            let relative_path = input
                .file_name()
                .and_then(|name| name.to_str())
                .map(ToOwned::to_owned)
                .with_context(|| format!("invalid file name {}", input.display()))?;
            files.push(LocalFile {
                source_path: input.clone(),
                relative_path,
                size: metadata.len(),
            });
            continue;
        }

        if metadata.is_dir() {
            let root_name = input
                .file_name()
                .and_then(|name| name.to_str())
                .map(ToOwned::to_owned)
                .with_context(|| format!("invalid directory name {}", input.display()))?;
            for entry in WalkDir::new(input).into_iter().filter_map(Result::ok) {
                if !entry.file_type().is_file() {
                    continue;
                }
                let rel = entry.path().strip_prefix(input)?;
                let relative_path = Path::new(&root_name)
                    .join(rel)
                    .to_string_lossy()
                    .replace('\\', "/");
                files.push(LocalFile {
                    source_path: entry.path().to_path_buf(),
                    relative_path,
                    size: entry.metadata()?.len(),
                });
            }
            continue;
        }

        bail!("{} is neither a file nor a directory", input.display());
    }

    if files.is_empty() {
        bail!("no files to send");
    }
    Ok(files)
}

pub fn build_manifest(session_id: String, files: &[LocalFile]) -> anyhow::Result<TransferManifest> {
    let entries = files
        .iter()
        .map(hash_file_entry)
        .collect::<anyhow::Result<Vec<_>>>()?;

    Ok(TransferManifest {
        session_id,
        files: entries,
        chunk_size: DEFAULT_CHUNK_SIZE,
        protocol_version: PROTOCOL_VERSION,
    })
}

fn hash_file_entry(file: &LocalFile) -> anyhow::Result<FileEntry> {
    let mut input = fs::File::open(&file.source_path)
        .with_context(|| format!("cannot open {}", file.source_path.display()))?;
    let mut whole = blake3::Hasher::new();
    let mut chunk_hashes = Vec::new();
    let mut buffer = vec![0u8; DEFAULT_CHUNK_SIZE as usize];

    loop {
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        whole.update(&buffer[..n]);
        chunk_hashes.push(*blake3::hash(&buffer[..n]).as_bytes());
    }

    Ok(FileEntry {
        relative_path: file.relative_path.clone(),
        size: file.size,
        blake3_hash: *whole.finalize().as_bytes(),
        chunk_hashes,
    })
}
