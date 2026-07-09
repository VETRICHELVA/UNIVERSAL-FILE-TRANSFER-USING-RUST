
## What it is

- `ft` (binary): CLI with subcommands to `send`, `receive`, `resume`, and `serve` a relay.
- `ft-relay`: a small Axum + Tokio WebSocket relay used by the CLI. The relay pairs a single sender and receiver per session code.
- End-to-end encryption: chunks hashed with BLAKE3 and encrypted with ChaCha20-Poly1305 before relay transit.
- Resumable: interrupted receives store state in `.transfer-state-<code>.json`.
- QUIC foundation: local pinned-certificate QUIC smoke test and groundwork for peer-to-peer transport.

## Quick Start

Prerequisites:

- Rust toolchain (stable) and `cargo`.

Build the workspace:

```bash
cargo build --workspace --release
```

Run a local relay (two options):

- Using the CLI: run the built `ft` serve command

```bash
cargo run -p ft-cli -- serve --bind 127.0.0.1:4433
```

- Or run the relay crate directly

```bash
cargo run -p ft-relay
```

Send and receive (example):

Terminal A (receive):

```bash
cargo run -p ft-cli -- receive SESSION-CODE --output ./received
```

Terminal B (send):

```bash
cargo run -p ft-cli -- send ./path/to/file.zip --code SESSION-CODE
```

Omit `--code` on `send` to auto-generate a human-friendly code (format: `word-word-####`).

Run the QUIC pinned-certificate smoke test:

```bash
cargo run -p ft-cli -- quic-smoke
```

## CLI Summary

- `ft send <paths...>`: send files or directories to a session code; prints QR and code.
- `ft receive <code>`: receive files for a session code into `--output` directory.
- `ft resume <code>`: resume an interrupted receive using the same code and output.
- `ft serve`: run a relay that forwards encrypted frames (bind with `--bind`).

See the CLI definitions in [crates/ft-cli/src/cli.rs](crates/ft-cli/src/cli.rs#L1-L120).

## Security notes

- The relay never receives file encryption keys or plaintext — only encrypted protocol frames are forwarded.
- Treat relays as untrusted transport: run your own relay when possible or use TLS/WSS in front of the relay.
- Resumable state files (prefixed `.transfer-state-`) contain transfer metadata but not the raw plaintext; handle them carefully.

## Development notes

- Primary crates: [crates/ft-cli](crates/ft-cli/Cargo.toml#L1-L40), [crates/ft-relay](crates/ft-relay/Cargo.toml#L1-L40), [crates/ft-proto](crates/ft-proto/Cargo.toml#L1-L20).
- Key entrypoints: [crates/ft-cli/src/main.rs](crates/ft-cli/src/main.rs#L1-L80), [crates/ft-relay/src/routes.rs](crates/ft-relay/src/routes.rs#L1-L200).
- Build and run with `cargo run -p ft-cli` (CLI) or `cargo run -p ft-relay` (standalone relay).

## Contributing

Contributions and bug reports welcome. Open a PR with a short description of changes and rationale.

## License

This workspace uses the MIT license (see [Cargo.toml](Cargo.toml#L1-L20)).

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
