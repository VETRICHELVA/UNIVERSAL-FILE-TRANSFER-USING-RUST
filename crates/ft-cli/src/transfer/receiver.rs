use crate::{crypto, progress, transfer::resume::ResumeState};
use anyhow::{bail, Context};
use ft_proto::{ResumeFileChunks, TransferManifest, WireMessage};
use futures_util::{Sink, SinkExt, StreamExt};
use std::{
    collections::BTreeMap,
    io::{Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
};
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub async fn receive(code: String, output: PathBuf, relay: String) -> anyhow::Result<()> {
    std::fs::create_dir_all(&output)?;
    let cipher = crypto::cipher_from_code(&code)?;
    let url = format!(
        "{}/session/{}/ws?role=receiver",
        relay.trim_end_matches('/'),
        code
    );

    println!("Connecting to relay {relay} ...");
    let (ws, _) = connect_async(&url)
        .await
        .context("failed to connect to relay")?;
    let (mut write, mut read) = ws.split();

    let manifest = wait_for_manifest(&mut read).await?;
    validate_manifest(&manifest)?;
    println!("Receiving {} file(s).", manifest.files.len());

    let state_path = ResumeState::path_for(&output, &manifest.session_id);
    let mut state = ResumeState::load_or_new(&state_path, &manifest);
    let resume_chunks = manifest
        .files
        .iter()
        .map(|file| ResumeFileChunks {
            relative_path: file.relative_path.clone(),
            received_chunks: state.chunks_for(&file.relative_path),
        })
        .collect();

    write_wire(
        &mut write,
        &WireMessage::ResumeRequest {
            chunks: resume_chunks,
        },
    )
    .await?;

    let total = manifest.files.iter().map(|file| file.size).sum();
    let already_done = completed_bytes(&manifest, &state);
    let bar = progress::bytes_bar(total, "Receiving");
    bar.set_position(already_done);

    let files_by_path = manifest
        .files
        .iter()
        .map(|file| (file.relative_path.clone(), file.clone()))
        .collect::<BTreeMap<_, _>>();

    while let Some(msg) = read.next().await {
        let msg = msg?;
        let Message::Binary(bytes) = msg else {
            continue;
        };
        match bincode::deserialize::<WireMessage>(&bytes)? {
            WireMessage::FileStart { relative_path } => {
                let dest = safe_output_path(&output, &relative_path)?;
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            WireMessage::Chunk(chunk) => {
                let file_entry = files_by_path
                    .get(&chunk.relative_path)
                    .with_context(|| format!("chunk for unknown file {}", chunk.relative_path))?;
                let plaintext = crypto::decrypt(&cipher, chunk.nonce, &chunk.ciphertext)?;
                if plaintext.len() != chunk.plaintext_len as usize {
                    bail!(
                        "decrypted chunk length mismatch for {}",
                        chunk.relative_path
                    );
                }
                if *blake3::hash(&plaintext).as_bytes() != chunk.plaintext_hash {
                    bail!("chunk hash mismatch for {}", chunk.relative_path);
                }
                if file_entry.chunk_hashes.get(chunk.index as usize) != Some(&chunk.plaintext_hash)
                {
                    bail!("manifest chunk hash mismatch for {}", chunk.relative_path);
                }

                let dest = safe_output_path(&output, &chunk.relative_path)?;
                write_chunk(&dest, manifest.chunk_size, chunk.index, &plaintext)?;
                state.mark_received(&chunk.relative_path, chunk.index);
                state.persist(&state_path)?;
                bar.inc(plaintext.len() as u64);
            }
            WireMessage::FileEnd { relative_path } => {
                verify_file(
                    &output,
                    files_by_path
                        .get(&relative_path)
                        .context("unknown file end")?,
                )?;
            }
            WireMessage::TransferDone => {
                verify_all(&output, &manifest)?;
                let _ = std::fs::remove_file(&state_path);
                bar.finish_with_message("Received");
                println!("Transfer complete.");
                return Ok(());
            }
            WireMessage::Error { message } => bail!("sender error: {message}"),
            WireMessage::Manifest(_) | WireMessage::ResumeRequest { .. } => {}
        }
    }

    state.persist(&state_path)?;
    bail!("connection closed before transfer completed; resume with `ft resume {code}`")
}

async fn wait_for_manifest<R>(read: &mut R) -> anyhow::Result<TransferManifest>
where
    R: StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    while let Some(msg) = read.next().await {
        let msg = msg?;
        match msg {
            Message::Text(text) if text.contains("waiting") => {
                println!("Waiting for sender...");
            }
            Message::Text(text) if text.contains("paired") => {
                println!("Paired with sender.");
            }
            Message::Binary(bytes) => {
                if let WireMessage::Manifest(manifest) = bincode::deserialize(&bytes)? {
                    return Ok(manifest);
                }
            }
            _ => {}
        }
    }
    bail!("relay connection closed before manifest arrived")
}

fn validate_manifest(manifest: &TransferManifest) -> anyhow::Result<()> {
    if manifest.protocol_version != ft_proto::PROTOCOL_VERSION {
        bail!("unsupported protocol version {}", manifest.protocol_version);
    }
    if manifest.chunk_size == 0 {
        bail!("manifest has zero chunk size");
    }
    for file in &manifest.files {
        let expected_chunks = file.size.div_ceil(manifest.chunk_size) as usize;
        if file.chunk_hashes.len() != expected_chunks {
            bail!("invalid chunk count for {}", file.relative_path);
        }
    }
    Ok(())
}

fn completed_bytes(manifest: &TransferManifest, state: &ResumeState) -> u64 {
    manifest
        .files
        .iter()
        .map(|file| {
            state
                .chunks_for(&file.relative_path)
                .into_iter()
                .map(|idx| {
                    let offset = idx as u64 * manifest.chunk_size;
                    file.size.saturating_sub(offset).min(manifest.chunk_size)
                })
                .sum::<u64>()
        })
        .sum()
}

fn safe_output_path(output: &Path, relative_path: &str) -> anyhow::Result<PathBuf> {
    let rel = Path::new(relative_path);
    let mut clean = PathBuf::new();
    for component in rel.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            _ => bail!("unsafe relative path in manifest: {relative_path}"),
        }
    }
    if clean.as_os_str().is_empty() {
        bail!("empty relative path in manifest");
    }
    Ok(output.join(clean))
}

fn write_chunk(path: &Path, chunk_size: u64, index: u32, plaintext: &[u8]) -> anyhow::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(path)?;
    file.seek(SeekFrom::Start(index as u64 * chunk_size))?;
    file.write_all(plaintext)?;
    Ok(())
}

fn verify_file(output: &Path, entry: &ft_proto::FileEntry) -> anyhow::Result<()> {
    let path = safe_output_path(output, &entry.relative_path)?;
    let mut file =
        std::fs::File::open(&path).with_context(|| format!("cannot verify {}", path.display()))?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    if *hasher.finalize().as_bytes() != entry.blake3_hash {
        bail!("final hash mismatch for {}", entry.relative_path);
    }
    Ok(())
}

fn verify_all(output: &Path, manifest: &TransferManifest) -> anyhow::Result<()> {
    for file in &manifest.files {
        verify_file(output, file)?;
    }
    Ok(())
}

async fn write_wire<W>(write: &mut W, msg: &WireMessage) -> anyhow::Result<()>
where
    W: Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
{
    write
        .send(Message::Binary(bincode::serialize(msg)?))
        .await
        .context("failed to send websocket frame")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_output_path_accepts_nested_relative_paths() {
        let path = safe_output_path(Path::new("/tmp/out"), "folder/file.txt").unwrap();
        assert_eq!(path, Path::new("/tmp/out/folder/file.txt"));
    }

    #[test]
    fn safe_output_path_rejects_traversal() {
        assert!(safe_output_path(Path::new("/tmp/out"), "../secret.txt").is_err());
        assert!(safe_output_path(Path::new("/tmp/out"), "/etc/passwd").is_err());
    }
}
