# Universal File Transfer CLI

A Rust workspace for an account-free file transfer CLI inspired by the attached build guide.

This implementation provides:

- `ft serve` / `ft-relay`: an Axum + Tokio WebSocket relay.
- `ft send`: generates a human-readable session code, renders a terminal QR code, builds a manifest, hashes chunks with BLAKE3, encrypts chunks with ChaCha20-Poly1305, and streams them through the relay.
- `ft receive`: pairs with a sender using the session code, writes files safely under an output directory, verifies every chunk and final file hash, and stores resumable state in `.transfer-state-<code>.json`.
- `ft resume`: continues an interrupted receive using the same session code and output directory.
- QUIC endpoint foundation with per-session self-signed certificates and pinned-client trust.

The relay forwards encrypted protocol frames only. It does not derive or receive the file encryption key.

## Build

```bash
cargo build
```

## Run Locally

Terminal 1:

```bash
cargo run -p ft-cli -- serve --bind 127.0.0.1:4433
```

Terminal 2:

```bash
cargo run -p ft-cli -- receive swift-cedar-1234 --output ./received
```

Terminal 3:

```bash
cargo run -p ft-cli -- send ./some-file.zip --code swift-cedar-1234
```

You can omit `--code` on `send` to generate a random `word-word-####` code.

## Verify QUIC Foundation

```bash
cargo run -p ft-cli -- quic-smoke
```

This runs a local QUIC bidirectional-stream round trip where the client trusts only the generated peer certificate.

## Custom Relay

```bash
cargo run -p ft-cli -- serve --bind 0.0.0.0:4433
cargo run -p ft-cli -- send ./file --relay ws://YOUR_RELAY_HOST:4433
cargo run -p ft-cli -- receive SESSION-CODE --relay ws://YOUR_RELAY_HOST:4433
```

## Notes

This is a working relay-backed file-transfer milestone plus the QUIC endpoint foundation. The guide's full QUIC peer-to-peer file transport, SPAKE2 exchange, NAT traversal, and direct-connection fallback are natural next milestones. The current build keeps file bytes end-to-end encrypted before relay transit and preserves the CLI shape from the guide.
