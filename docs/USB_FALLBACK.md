# USB playback in preview 4

These instructions describe the separate WinUSB app. Do not use its driver handoff while the native service is installed. For native playback, follow [setup](SETUP.md).

The [current release](https://github.com/jvnee/serein/releases/latest) includes
a USB app ZIP. Extract the whole ZIP and run its bundled Windows app.
Keep the DLLs, scripts, and license/source folders together. Read the pairing and
driver-restoration steps below before starting a session.

The [next desktop bundle](USB_SETUP.md) has the redesigned interface and mode
switching. Those controls are not in this published package.

## How it works

serein sends Windows audio to Bluetooth headphones. LDAC playback has been tested with the Sony WH-1000XM5 and a UGREEN Bluetooth 5.4 adapter (`33FA:0010`). The app works from the profiles reported by the headphones, so it can also connect to compatible speakers and headsets from other brands.

## Windows app

Run the build from the repository root with Rust and .NET Framework 4.8 installed.

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File app/build.ps1
& .\target\serein\serein.exe
```

Keep the files in `target/serein` together. Select an adapter and a headset. On first use, Windows approval installs the playback files under Program Files. Setup leaves the Bluetooth driver alone. Use **Pair and play** to create or repair an serein pairing. It replaces the saved key after the new pairing succeeds. Use **Start playback** if the headset is already paired with serein.

serein captures the default Windows playback output and follows its volume and mute controls. The stream panel reports the codec, sample rate, channel mode, PCM bit depth and a three-second average of encoded audio sent to the controller. It shows controller link quality during playback. The battery icon displays the percentage Windows last reported, when available.

The [bitrate report](BITRATE_REPORT.md) distinguishes the requested preset, active codec mode and measured send rate. The [native driver status](STATUS.md#windows-native-profile-feasibility) describes the Windows-owned-radio path and its current test requirements.

**Start playback** prepares the selected adapter after one Windows approval per listening session. With a saved serein pairing, you can start with the headphones off. Leave serein open and turn them on when you want to listen. If the link drops, the app waits and reconnects in the same session. Stop playback or close the app to return the adapter to Windows. If Windows already has the headphones connected, disconnect them in Windows or turn them off before starting. Some headsets keep just one bond for a radio address, so Windows and serein pairings may require separate radios.

With a saved serein pairing and a Barrot USB adapter, **Driver options → Start LDAC at Windows sign-in** starts background playback now and at future sign-ins using the selected LDAC bitrate. Setup needs administrator approval once. The background task takes over that USB adapter and waits for the headphones with the app closed. **Turn off background playback** stops it and returns the adapter to Windows. A live reboot test with the UGREEN adapter and WH-1000XM5 played Windows music at the 990 kbps preset.

LDAC runs at 48 kHz stereo. Choose 330, 660 or 990 kbps and 16-, 24- or 32-bit input precision. Both settings can change during playback. If you turn on **Auto bitrate**, the selected bitrate becomes the ceiling. serein steps down when the signal stays weak or packets back up, then steps back up as the link clears. Windows controls the format of the source mix.

**Auto (prefer LDAC)** checks the headset's codec capabilities at 48 kHz stereo and prefers LDAC, then aptX HD, aptX, and SBC. You can also select a codec explicitly. aptX, aptX HD, SBC, and SBC XQ are experimental. aptX HD uses 24-bit PCM input. aptX, SBC, and SBC XQ use 16-bit input. XQ requires a headset that advertises the required mode and bitpool. Install Zig or set `OPENLDAC_ZIG` before building to include the optional encoders. Their sources and licenses are in [`vendor/aptx`](../vendor/aptx) and [`vendor/sbc`](../vendor/sbc).

serein starts in Windows Bluetooth mode unless you saved a different adapter with the connection prompt. Select a compatible adapter to use serein playback. serein temporarily takes over that adapter through WinUSB. **Disconnect** ends playback and restores Windows Bluetooth. If recovery is pending, use **Driver options → Restore Windows Bluetooth**. Reconnect an unplugged adapter in its original USB port first. For a Barrot USB adapter with ID 33FA:0010 and no recovery record, serein can use the original Barrot driver if it is still installed. Pairing in serein can replace a Windows pairing on the same radio. If Windows sees the headphones after a restore and still cannot connect, remove just those headphones in Windows Bluetooth settings and pair them again in Windows.

The serein driver path supports Barrot `33FA:0010` and `33FA:0012`, with experimental support for CSR `0A12:0001` and Intel laptop controllers `8087:0026`, `8087:0029`, `8087:0032`, and `8087:0033`. The Intel path requires operational firmware to survive the handoff. Choose **Windows Bluetooth (built-in or USB)** to keep a laptop or other radio on its Windows driver. Windows handles playback and picks the codec in that mode. More radio families, selectable sample rates, direct LE Audio and Auracast remain open.

## SBC controls

Capture polling is independent of packet duration. The USB engine requests a
100 ms WASAPI buffer and drains it every 2 ms between encode deadlines; it scopes
Windows' finer timer resolution to active playback. These defaults apply to all
codecs and receivers. Users do not need to tune capture timing for each speaker.

Choose **SBC** or **SBC XQ** and open **Format options** for block size
(4/8/12/16), subbands (4/8), and Loudness/SNR allocation. These are negotiated with the receiver;
reconnect after changing them. Unsupported formats are rejected instead of
being silently substituted.

The bitpool slider updates the active encoder during playback. Its range is
limited by the negotiated receiver range, the encoder, and the media packet size.
**Override device maximum** allows media frames above the advertised maximum;
enable it and reconnect before selecting higher values. Signalling retains the
receiver's accepted range so enabling the option does not itself require the
receiver to accept a higher advertised limit. The speaker may still reject or
drop higher-bitpool audio. Valid SBC frame and output-buffer limits remain enforced.
With eight subbands, the implementation supports up to 250 for stereo/joint
stereo, or 128 for dual channel. Four subbands lower those limits. The negotiated
packet size can reduce them further. These are bitpool numbers, not kbps.

SBC XQ starts at bitpool 38 in dual channel. Custom values change the actual
bitrate. The app reports the active channel mode and a three-second send average.

## LHDC V5 builds

Use `app/build.ps1 -IncludeLhdc` with Zig available to include the experimental
LHDC encoder and its license/source bundle. Choose **LHDC V5 · experimental**
in the codec picker. Auto selection continues to prefer the established codecs.

The initial format is 400 kbps, 48 kHz stereo, with 16/24-bit input selected from
the receiver's advertised V5 capabilities. V3/V4, higher sample rates, adaptive
LHDC and lossless extensions are not implemented. Negotiation, packet limits,
DLL loading and independent decoding have lab coverage. No physical LHDC
receiver has been tested; the XM5 does not support this codec.

## Opus builds

Build with `app/build.ps1 -IncludeOpus` and Zig available. The build downloads
libopus 1.6.1 from Xiph.Org and verifies its published SHA-256 before compilation.
Choose **Opus (Android)** or **Opus (PipeWire)** in the grouped codec picker. They
are distinct Bluetooth formats and require a receiver advertising that exact
format. Both use 48 kHz stereo, 20 ms frames and 256 kbps CBR. Opus is not part of
the native Windows service.

Protocol tests cover negotiation, unsupported capabilities, MTU rejection and
RTP clock rollover. `tools/check-opus.c` loads the built DLL and checks 50 packets
through the upstream decoder, stereo isolation, and invalid input handling.
No Opus-capable headphones have had a physical test yet.

## Run the checks

Use PowerShell 7 from the repository root. The two PowerShell probes work without Rust. The remaining checks need Rust 1.85 or later, plus `rustfmt` and `clippy`.

```powershell
./tools/probe-winsock.ps1
./tools/measure-loopback.ps1 -TestTone
cargo fmt --all -- --check
cargo build --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --all-targets
```

Build and run the Windows release diagnostic from the same directory.

```powershell
cargo build --locked --release -p bt-hci --example probe-winusb
& .\target\release\examples\probe-winusb.exe --status
```

`--status` reads the radios Windows owns without switching drivers. To probe a controller that already uses WinUSB, pass its USB interface path. Use `--inquiry` for a Classic scan, `--name <12-digit Bluetooth address>` to check a name, or `--link <12-digit Bluetooth address>` to test opening and closing the Classic data link. `--avdtp <12-digit Bluetooth address>` checks audio capabilities and uses a saved serein bond when one exists.

`--pair <12-digit Bluetooth address>` creates an serein bond and reads audio capabilities. Run it from a terminal so you can confirm the pairing. Use `--yes` for a scripted test you have already approved. serein encrypts link keys with Windows DPAPI and keeps them separate from Windows pairings.

Append `--clip <file.ldac>` to `--pair` or `--avdtp` to try a short reference tone over a secured link. The probe accepts up to 10 seconds of raw stereo LDAC frames at one sample rate. See the [reference clip instructions](LDAC_BITSTREAM.md#reference-playback-clips) for generating a quiet test file.

For an experimental Windows audio stream, append `--loopback 660` or `--loopback 990` to `--avdtp` after creating an serein bond. Windows loopback uses the default multimedia output and needs a 48 kHz stereo mix. Run the executable with just `--audio-format` to check the mix without recording audio or taking over the Bluetooth adapter. Stop a live stream with Ctrl+C or use `--seconds 30` for a timed test. Both bitrates played Windows music through the UGREEN Barrot and XM5 in separate 30-second tests.

The loopback probe plays a quiet 440 Hz tone with `-TestTone` and reports audio levels. For the Barrot controller probe and remaining physical tests, see the [build status](STATUS.md). See [decisions](DECISIONS.md), [specification notes](SPEC_NOTES.md), and the [LDAC bitstream notebook](LDAC_BITSTREAM.md) for engineering context.

To use the workspace-local Rust toolchain on this machine, set these variables in your PowerShell session before running the Cargo commands:

```powershell
$env:RUSTUP_HOME = Join-Path $PWD '.toolchain/rustup'
$env:CARGO_HOME = Join-Path $PWD '.toolchain/cargo'
$env:Path = "$(Join-Path $env:CARGO_HOME 'bin');$env:Path"
```
