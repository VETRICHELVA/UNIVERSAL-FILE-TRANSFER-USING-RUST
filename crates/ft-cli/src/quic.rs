use anyhow::Context;
use quinn::{ClientConfig, Endpoint, ServerConfig};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use std::{net::SocketAddr, sync::Arc};

const ALPN: &[u8] = b"ft/1";

pub struct ServerEndpoint {
    pub endpoint: Endpoint,
    pub certificate_der: Vec<u8>,
}

pub fn make_server_endpoint(bind_addr: SocketAddr) -> anyhow::Result<ServerEndpoint> {
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();

    let cert = rcgen::generate_simple_self_signed(vec!["localhost".to_string()])?;
    let certificate_der = cert.cert.der().to_vec();
    let private_key = PrivateKeyDer::Pkcs8(cert.key_pair.serialize_der().into());

    let mut server_crypto = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(certificate_der.clone())],
            private_key,
        )
        .context("failed to build QUIC TLS server config")?;
    server_crypto.alpn_protocols = vec![ALPN.to_vec()];

    let server_config = ServerConfig::with_crypto(Arc::new(
        quinn::crypto::rustls::QuicServerConfig::try_from(server_crypto)
            .context("failed to build QUIC server config")?,
    ));

    let endpoint = Endpoint::server(server_config, bind_addr)?;
    Ok(ServerEndpoint {
        endpoint,
        certificate_der,
    })
}

pub fn make_client_endpoint(peer_cert_der: &[u8]) -> anyhow::Result<Endpoint> {
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();

    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from(peer_cert_der.to_vec()))
        .context("failed to pin peer QUIC certificate")?;

    let mut client_crypto = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    client_crypto.alpn_protocols = vec![ALPN.to_vec()];

    let client_config = ClientConfig::new(Arc::new(
        quinn::crypto::rustls::QuicClientConfig::try_from(client_crypto)
            .context("failed to build QUIC client config")?,
    ));

    let mut endpoint = Endpoint::client("0.0.0.0:0".parse()?)?;
    endpoint.set_default_client_config(client_config);
    Ok(endpoint)
}

pub async fn smoke_test() -> anyhow::Result<()> {
    let server = make_server_endpoint("127.0.0.1:0".parse()?)?;
    let server_addr = server.endpoint.local_addr()?;
    let client = make_client_endpoint(&server.certificate_der)?;

    let server_task = tokio::spawn(async move {
        let incoming = server
            .endpoint
            .accept()
            .await
            .context("server did not receive QUIC connection")?;
        let connection = incoming.await.context("server failed QUIC handshake")?;
        let (mut send, mut recv) = connection
            .accept_bi()
            .await
            .context("server failed to accept bidirectional stream")?;
        let mut payload = [0u8; 4];
        recv.read_exact(&mut payload)
            .await
            .context("server failed to read ping")?;
        anyhow::ensure!(&payload == b"ping", "unexpected QUIC smoke payload");
        send.write_all(b"pong")
            .await
            .context("server failed to write pong")?;
        send.finish().context("server failed to finish stream")?;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        anyhow::Ok(())
    });

    let connection = client
        .connect(server_addr, "localhost")?
        .await
        .context("client failed pinned QUIC handshake")?;
    let (mut send, mut recv) = connection
        .open_bi()
        .await
        .context("client failed to open bidirectional stream")?;
    send.write_all(b"ping")
        .await
        .context("client failed to write ping")?;
    send.finish().context("client failed to finish stream")?;

    let mut reply = [0u8; 4];
    recv.read_exact(&mut reply)
        .await
        .context("client failed to read pong")?;
    anyhow::ensure!(&reply == b"pong", "unexpected QUIC smoke reply");

    server_task.await.context("QUIC smoke task panicked")??;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn pinned_client_can_open_stream_to_server() {
        smoke_test().await.unwrap();
    }

    #[tokio::test]
    async fn unpinned_client_rejects_server_certificate() {
        let server = make_server_endpoint("127.0.0.1:0".parse().unwrap()).unwrap();
        let other_server = make_server_endpoint("127.0.0.1:0".parse().unwrap()).unwrap();
        let server_addr = server.endpoint.local_addr().unwrap();
        let client = make_client_endpoint(&other_server.certificate_der).unwrap();

        let server_task = tokio::spawn(async move {
            if let Some(incoming) = server.endpoint.accept().await {
                let _ = incoming.await;
            }
        });

        let result = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            client.connect(server_addr, "localhost").unwrap(),
        )
        .await;

        assert!(matches!(result, Ok(Err(_)) | Err(_)));
        server_task.abort();
    }
}
