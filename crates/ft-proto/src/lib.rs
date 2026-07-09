use serde::{Deserialize, Serialize};

pub const DEFAULT_CHUNK_SIZE: u64 = 4 * 1024 * 1024;
pub const PROTOCOL_VERSION: u8 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferManifest {
    pub session_id: String,
    pub files: Vec<FileEntry>,
    pub chunk_size: u64,
    pub protocol_version: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    pub relative_path: String,
    pub size: u64,
    pub blake3_hash: [u8; 32],
    pub chunk_hashes: Vec<[u8; 32]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WireMessage {
    Manifest(TransferManifest),
    ResumeRequest { chunks: Vec<ResumeFileChunks> },
    FileStart { relative_path: String },
    Chunk(EncryptedChunk),
    FileEnd { relative_path: String },
    TransferDone,
    Error { message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumeFileChunks {
    pub relative_path: String,
    pub received_chunks: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedChunk {
    pub relative_path: String,
    pub index: u32,
    pub nonce: [u8; 12],
    pub ciphertext: Vec<u8>,
    pub plaintext_len: u32,
    pub plaintext_hash: [u8; 32],
}
