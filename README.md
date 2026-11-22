# OpenLDAC for Windows

OpenLDAC is an early-stage project to send Windows system audio to a Sony WH-1000XM5 over Bluetooth Classic using an original LDAC encoder. The workspace contains Windows probes and an offline HCI, L2CAP, and AVDTP stack. The first hardware target is the UGREEN Bluetooth 5.4 adapter with Barrot USB ID `33FA:0010`.

## Run the checks

From the repository root, use PowerShell 7. The Winsock and loopback probes can run without Rust. For the Rust checks, use Rust 1.85 or later with `rustfmt` and `clippy`.

```powershell
./tools/probe-winsock.ps1
./tools/measure-loopback.ps1 -TestTone
cargo fmt --all -- --check
cargo build --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --all-targets
```

The loopback probe plays a quiet 440 Hz tone with `-TestTone` and reports audio levels. For the Barrot controller probe and remaining physical tests, see the [build status](docs/STATUS.md). See [decisions](docs/DECISIONS.md), [specification notes](docs/SPEC_NOTES.md), and the [LDAC bitstream notebook](docs/LDAC_BITSTREAM.md) for engineering context.

To use the workspace-local Rust toolchain on this machine, set these variables in your PowerShell session before running the Cargo commands:

```powershell
$env:RUSTUP_HOME = Join-Path $PWD '.toolchain/rustup'
$env:CARGO_HOME = Join-Path $PWD '.toolchain/cargo'
$env:Path = "$(Join-Path $env:CARGO_HOME 'bin');$env:Path"
```
