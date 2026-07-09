use anyhow::Context;
use ft_proto::TransferManifest;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ResumeState {
    pub session_id: String,
    pub files: BTreeMap<String, FileState>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct FileState {
    pub size: u64,
    pub blake3_hash: String,
    pub received_chunks: BTreeSet<u32>,
}

impl ResumeState {
    pub fn path_for(output: &Path, session_id: &str) -> PathBuf {
        output.join(format!(".transfer-state-{session_id}.json"))
    }

    pub fn load_or_new(path: &Path, manifest: &TransferManifest) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<ResumeState>(&bytes).ok())
            .filter(|state| state.session_id == manifest.session_id)
            .unwrap_or_else(|| {
                let mut files = BTreeMap::new();
                for file in &manifest.files {
                    files.insert(
                        file.relative_path.clone(),
                        FileState {
                            size: file.size,
                            blake3_hash: hex::encode(file.blake3_hash),
                            received_chunks: BTreeSet::new(),
                        },
                    );
                }
                ResumeState {
                    session_id: manifest.session_id.clone(),
                    files,
                }
            })
    }

    pub fn persist(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(self)?;
        fs::write(path, bytes).with_context(|| format!("cannot write {}", path.display()))
    }

    pub fn mark_received(&mut self, relative_path: &str, index: u32) {
        self.files
            .entry(relative_path.to_string())
            .or_default()
            .received_chunks
            .insert(index);
    }

    pub fn chunks_for(&self, relative_path: &str) -> Vec<u32> {
        self.files
            .get(relative_path)
            .map(|file| file.received_chunks.iter().copied().collect())
            .unwrap_or_default()
    }
}
