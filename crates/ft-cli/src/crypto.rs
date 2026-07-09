use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Nonce,
};
use hkdf::Hkdf;
use rand::RngCore;
use sha2::Sha256;

pub fn cipher_from_code(code: &str) -> anyhow::Result<ChaCha20Poly1305> {
    let hk = Hkdf::<Sha256>::new(Some(b"universal-ft-v1"), code.as_bytes());
    let mut key = [0u8; 32];
    hk.expand(b"ft-chacha20poly1305-key", &mut key)
        .map_err(|_| anyhow::anyhow!("failed to derive transfer key"))?;
    Ok(ChaCha20Poly1305::new((&key).into()))
}

pub fn chunk_nonce(index: u32) -> [u8; 12] {
    let mut nonce = [0u8; 12];
    nonce[..4].copy_from_slice(&index.to_be_bytes());
    rand::thread_rng().fill_bytes(&mut nonce[4..]);
    nonce
}

pub fn encrypt(
    cipher: &ChaCha20Poly1305,
    nonce: [u8; 12],
    plaintext: &[u8],
) -> anyhow::Result<Vec<u8>> {
    cipher
        .encrypt(Nonce::from_slice(&nonce), plaintext)
        .map_err(|_| anyhow::anyhow!("chunk encryption failed"))
}

pub fn decrypt(
    cipher: &ChaCha20Poly1305,
    nonce: [u8; 12],
    ciphertext: &[u8],
) -> anyhow::Result<Vec<u8>> {
    cipher
        .decrypt(Nonce::from_slice(&nonce), ciphertext)
        .map_err(|_| anyhow::anyhow!("chunk decryption failed"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_code_round_trips_payload() {
        let cipher = cipher_from_code("swift-cedar-1234").unwrap();
        let nonce = chunk_nonce(7);
        let encrypted = encrypt(&cipher, nonce, b"payload").unwrap();
        let decrypted = decrypt(&cipher, nonce, &encrypted).unwrap();
        assert_eq!(decrypted, b"payload");
    }

    #[test]
    fn different_code_cannot_decrypt_payload() {
        let sender = cipher_from_code("swift-cedar-1234").unwrap();
        let receiver = cipher_from_code("amber-maple-5678").unwrap();
        let nonce = chunk_nonce(1);
        let encrypted = encrypt(&sender, nonce, b"payload").unwrap();
        assert!(decrypt(&receiver, nonce, &encrypted).is_err());
    }
}
