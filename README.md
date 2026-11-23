# OpenLDAC for Windows

OpenLDAC is an early-stage project to send Windows system audio to a Sony WH-1000XM5 over Bluetooth Classic. The workspace contains Windows probes, HCI, L2CAP, and AVDTP code, and an original 48 kHz stereo LDAC encoder. The first hardware target is the UGREEN Bluetooth 5.4 adapter with Barrot USB ID `33FA:0010`.

## Windows app

Build from the repository root with Rust and the Windows .NET Framework 4.8 installed:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File app/build.ps1
& .\target\OpenLDAC\OpenLDAC.exe
```

Keep the contents of `target/OpenLDAC` together. Select the Barrot adapter and your headphones, pair once in OpenLDAC, and start playback. The app captures the default Windows playback output. The stream view reports the codec, sampling frequency, channel mode, measured encoded bitrate, active PCM bit depth, and the Windows input format.

In **Audio settings**, choose a **LDAC bitrate** of 330, 660, or 990 kbps and a **PCM bit depth** of 16, 24, or 32 bits. Both settings can change during playback. OpenLDAC rounds the captured samples to the selected PCM precision before LDAC encoding. Higher bit depths preserve more of the captured sample precision when the source provides it. The Windows mix format is managed separately by Windows.

Enable **Auto bitrate** to use the selected LDAC preset as a ceiling. OpenLDAC can step down when it sees sustained weak Classic Bluetooth signal or transmit congestion, then step back up after the link settles. It can still respond to congestion if the controller does not report signal strength.

OpenLDAC uses WinUSB to take temporary control of the selected USB adapter. **Driver options** lets you install WinUSB manually or restore the original Bluetooth driver. Playback and driver changes ask for Windows administrator approval. Stopping playback restores the Windows driver. Pairing with OpenLDAC can replace the headphones’ Windows bond on the same adapter.

The engine currently streams LDAC at 48 kHz in stereo. Support for other codecs, selectable sample rates, and integration as a Windows Bluetooth audio driver is outstanding.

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

Build and run the Windows release diagnostic from the repository root:

```powershell
cargo build --locked --release -p bt-hci --example probe-winusb
& .\target\release\examples\probe-winusb.exe --status
```

The status command reads the radios Windows currently owns. It requires no driver switch. To probe a WinUSB-bound controller, pass its USB interface path. Add `--inquiry` for a Classic scan, `--name <12-digit Bluetooth address>` for a directed name check, or `--link <12-digit Bluetooth address>` to open and close a temporary Classic ACL data link. `--avdtp <12-digit Bluetooth address>` attempts to read audio capabilities and authenticates first when OpenLDAC has a saved bond.

Run `--pair <12-digit Bluetooth address>` from an interactive terminal to create an OpenLDAC bond and read audio capabilities. The probe asks for confirmation because the headset can replace the existing Windows bond for the same radio. An explicitly approved scripted test can pass `--yes`. New link keys are encrypted using Windows DPAPI and saved separately from Windows Bluetooth pairings.

Append `--clip <file.ldac>` to `--pair` or `--avdtp` to try a short reference tone over a secured link. The probe accepts up to 10 seconds of raw stereo LDAC frames at one sample rate. See the [reference clip instructions](docs/LDAC_BITSTREAM.md#reference-playback-clips) for generating a quiet test file.

For an experimental Windows audio stream, append `--loopback 660` or `--loopback 990` to `--avdtp` after creating an OpenLDAC bond. Windows loopback uses the default multimedia output and needs a 48 kHz stereo mix. Run the executable with just `--audio-format` to check the mix without recording audio or taking over the Bluetooth adapter. Stop a live stream with Ctrl+C or use `--seconds 30` for a timed test. Both bitrates played Windows music through the UGREEN Barrot and XM5 in separate 30-second tests.

The loopback probe plays a quiet 440 Hz tone with `-TestTone` and reports audio levels. For the Barrot controller probe and remaining physical tests, see the [build status](docs/STATUS.md). See [decisions](docs/DECISIONS.md), [specification notes](docs/SPEC_NOTES.md), and the [LDAC bitstream notebook](docs/LDAC_BITSTREAM.md) for engineering context.

To use the workspace-local Rust toolchain on this machine, set these variables in your PowerShell session before running the Cargo commands:

```powershell
$env:RUSTUP_HOME = Join-Path $PWD '.toolchain/rustup'
$env:CARGO_HOME = Join-Path $PWD '.toolchain/cargo'
$env:Path = "$(Join-Path $env:CARGO_HOME 'bin');$env:Path"
```
