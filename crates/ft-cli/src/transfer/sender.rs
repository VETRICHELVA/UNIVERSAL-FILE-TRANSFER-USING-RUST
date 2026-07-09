use crate::{crypto, pairing, progress, transfer::manifest};
use anyhow::{bail, Context};
use ft_proto::{WireMessage, DEFAULT_CHUNK_SIZE};
use futures_util::{Sink, SinkExt, StreamExt};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::PathBuf,
};
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub async fn send(paths: Vec<PathBuf>, relay: String, code: Option<String>) -> anyhow::Result<()> {
    let code = code.unwrap_or_else(pairing::generate_session_code);
    let files = manifest::collect_files(&paths)?;
    let manifest = manifest::build_manifest(code.clone(), &files)?;
    let cipher = crypto::cipher_from_code(&code)?;
    let url = format!(
        "{}/session/{}/ws?role=sender",
        relay.trim_end_matches('/'),
        code
    );
    let payload = format!(
        "ft://{}/session/{}",
        relay.replace("ws://", "").replace("wss://", ""),
        code
    );

    println!("Session code: {code}");
    if let Ok(qr) = pairing::render_qr_terminal(&payload) {
        println!("{qr}");
    }
    println!("Waiting for receiver via {relay} ...");

    let (ws, _) = connect_async(&url)
        .await
        .context("failed to connect to relay")?;
    let (mut write, mut read) = ws.split();

    wait_for_paired(&mut read).await?;
    println!("Receiver paired. Sending manifest...");
    write_wire(&mut write, &WireMessage::Manifest(manifest.clone())).await?;

    let resume = loop {
        let Some(msg) = read.next().await else {
            bail!("receiver disconnected before resume negotiation");
        };
        if let Message::Binary(bytes) = msg? {
            if let WireMessage::ResumeRequest { chunks } = bincode::deserialize(&bytes)? {
                break chunks;
            }
        }
    };
    let resume_map = resume
        .into_iter()
        .map(|entry| {
            (
                entry.relative_path,
                entry.received_chunks.into_iter().collect::<BTreeSet<_>>(),
            )
        })
        .collect::<BTreeMap<_, _>>();

    let total_bytes = manifest.files.iter().map(|file| file.size).sum();
    let bar = progress::bytes_bar(total_bytes, "Sending");

    for file in &files {
        write_wire(
            &mut write,
            &WireMessage::FileStart {
                relative_path: file.relative_path.clone(),
            },
        )
        .await?;

        let already_have = resume_map
            .get(&file.relative_path)
            .cloned()
            .unwrap_or_default();
        send_file_chunks(&mut write, &cipher, file, &already_have, &bar).await?;

        write_wire(
            &mut write,
            &WireMessage::FileEnd {
                relative_path: file.relative_path.clone(),
            },
        )
        .await?;
    }

    write_wire(&mut write, &WireMessage::TransferDone).await?;
    bar.finish_with_message("Sent");
    println!("Transfer complete.");
    Ok(())
}

async fn wait_for_paired<R>(read: &mut R) -> anyhow::Result<()>
where
    R: StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    while let Some(msg) = read.next().await {
        if let Message::Text(text) = msg? {
            if text.contains("paired") {
                return Ok(());
            }
        }
    }
    bail!("relay connection closed before pairing")
}

async fn send_file_chunks<W>(
    write: &mut W,
    cipher: &chacha20poly1305::ChaCha20Poly1305,
    file: &manifest::LocalFile,
    already_have: &BTreeSet<u32>,
    bar: &indicatif::ProgressBar,
) -> anyhow::Result<()>
where
    W: Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
{
    let mut input = std::fs::File::open(&file.source_path)?;
    let mut buffer = vec![0u8; DEFAULT_CHUNK_SIZE as usize];
    let mut index = 0u32;

    loop {
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        if already_have.contains(&index) {
            bar.inc(n as u64);
            index += 1;
            continue;
        }

        let nonce = crypto::chunk_nonce(index);
        let plaintext = &buffer[..n];
        let ciphertext = crypto::encrypt(cipher, nonce, plaintext)?;
        let chunk = ft_proto::EncryptedChunk {
            relative_path: file.relative_path.clone(),
            index,
            nonce,
            ciphertext,
            plaintext_len: n as u32,
            plaintext_hash: *blake3::hash(plaintext).as_bytes(),
        };
        write_wire(write, &WireMessage::Chunk(chunk)).await?;
        bar.inc(n as u64);
        index += 1;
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
