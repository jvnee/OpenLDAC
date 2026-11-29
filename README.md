<p align="center"><img src="docs/assets/hero.svg" width="100%" alt="OpenLDAC. LDAC audio for Windows. Pair your headphones and leave the app closed."></p>

<p align="center">
  <a href="https://github.com/jvnee/OpenLDAC/releases/latest"><img src="docs/assets/download.svg" width="282" height="66" alt="Download for Windows"></a>
  <a href="docs/SETUP.md"><img src="docs/assets/guide.svg" width="282" height="66" alt="Installation guide"></a>
</p>

<p align="center">Windows 11 x64 · experimental native driver · Test Mode required</p>

OpenLDAC sends Windows audio to LDAC headphones. Set it up once, choose
**Headphones (OpenLDAC Audio)** in Windows Sound, then turn your headphones on to
listen. The background service reconnects with the app closed. Your Bluetooth
adapter stays on its Windows driver.

## Features

- **Automatic playback.** The native service starts with Windows and reconnects when the headphones turn on.
- **Windows volume and mute.** Use the controls you already use.
- **Tray controls.** Open setup, diagnostics, or update checks from its menu. Exiting the tray app leaves the audio service running.
- **Connection diagnostics.** Read service status and recent playback events. Reports redact Bluetooth addresses and user-folder names before you copy them.
- **Daily update checks.** While the tray app runs, it checks the official GitHub release and tells you when a newer build is available.
- **Native or USB.** The native installer keeps Windows Bluetooth pairing. The separate USB app offers experimental codec choices through WinUSB.

<details>
<summary>See the Windows app</summary>

<p align="center"><img src="docs/assets/setup-window-v4.png" width="680" alt="OpenLDAC native playback window with diagnostics and update controls."></p>

The displayed codec preset and tested format are configuration information, not live telemetry. The animated waveform is branding, not an audio-level meter.

</details>

## Setup

<img src="docs/assets/setup-steps.svg" width="100%" alt="Pair in Windows, install OpenLDAC, then choose the OpenLDAC audio output.">

1. Prepare [Windows Test Mode](docs/SETUP.md#1-prepare-windows).
2. Pair your LDAC headphones in Windows Bluetooth.
3. Run the [latest setup EXE](https://github.com/jvnee/OpenLDAC/releases/latest), select your headphones, accept the test-certificate notice, and install.
4. Choose **Headphones (OpenLDAC Audio)** in Windows Sound. Play music.

After setup, the desktop app can stay closed. To remove playback, run the EXE,
choose **Remove playback**, and restart. The [full guide](docs/SETUP.md) covers
installation, removal, signing requirements and troubleshooting.

## Codecs

<img src="docs/assets/codecs.svg" width="100%" alt="Native playback uses LDAC. The separate USB build also implements SBC, SBC XQ, aptX, aptX HD, and two Opus Bluetooth formats.">

| Codec | Native installer | USB app | Current format |
| --- | --- | --- | --- |
| **LDAC** | Tested | Tested | Native: 990 kbps preset, 48 kHz stereo. USB: 330 / 660 / 990 kbps, 48 kHz. |
| SBC | — | Implemented, experimental | 48 kHz stereo; bitpool selected from the sink's capabilities. |
| SBC XQ | — | Implemented, experimental | 48 kHz dual channel, bitpool 38, 492 kbps. |
| aptX | — | Implemented, experimental | 384 kbps, 48 kHz stereo. |
| aptX HD | — | Implemented, experimental | 576 kbps, 48 kHz stereo, 24-bit encoder input. |
| Opus (Android) | — | Implemented, lab-tested | 256 kbps CBR, 48 kHz stereo, 20 ms packets. |
| Opus (PipeWire) | — | Implemented, lab-tested | Separate vendor format; same stereo encoder configuration. |

**The native download currently encodes LDAC only.** Other codec choices belong
to the [USB app](docs/USB_FALLBACK.md), which takes over the selected radio.
An encoder being present does not mean every headset supports its Bluetooth
format. Only matching advertised capabilities are selected.

LDAC is lossy at every preset. Selecting 24- or 32-bit PCM input does not make it
lossless. aptX and aptX HD use [libfreeaptx](vendor/aptx); Opus uses
[Xiph.Org libopus](vendor/opus). See [codec sources and licenses](docs/CODEC_LICENSES.md).

<details>
<summary>Other requested codecs and features</summary>

AAC, LHDC V5, aptX Adaptive, aptX Adaptive LL, aptX LL, FastStream, LC3, LE Audio
and Auracast are not implemented. The native bitrate picker, adaptive native LDAC
quality, battery telemetry, and automatic driver installation during updates are
also unfinished. Native headset play/pause/track gestures and sleep/resume still
need acceptance tests. Update checks open the official download page; they do not run downloaded code silently.

</details>

## Headphones and adapters

The native path uses the installed Windows Bluetooth driver, including on laptop
radios. There is no native USB chip allowlist. Setup selects a paired Classic
Bluetooth Audio Sink and checks its advertised LDAC capabilities.

| Hardware | Status |
| --- | --- |
| WH-1000XM5 + UGREEN Barrot `33FA:0010` | Music at 48 kHz/990 preset, Windows volume/mute, power-cycle reconnect and playback after a Windows restart tested on one PC. |
| Other LDAC headphones and speakers | Generic discovery and profile binding implemented; physical tests needed. |
| Intel, Realtek, MediaTek, Qualcomm, Broadcom and other Windows laptop/USB radios | Native transport uses Windows; each radio and driver combination still needs testing. |
| Headphones without LDAC, or LE Audio-only devices | Keep the original Windows audio driver. They cannot use this native LDAC preview. |

The USB app has a separate, narrower controller list. See
[compatibility notes](docs/COMPATIBILITY.md). Share hardware results using the
[compatibility report](https://github.com/jvnee/OpenLDAC/issues/new?template=compatibility.yml).

## How it works

<img src="docs/assets/connection.svg" width="100%" alt="Windows audio passes through the OpenLDAC service and Windows Bluetooth to your headphones. Illustrated connection flow, not live status.">

Windows sends sound to the OpenLDAC audio output. The background service captures
that output, encodes LDAC, and sends it through OpenLDAC's Bluetooth audio profile.
Windows keeps its Bluetooth radio driver and pairing. The desktop app manages
setup and diagnostics; it does not need to remain open for playback.

## Before you install

This is an experimental, locally test-signed driver release. **The native path
requires Test Mode and Secure Boot off.** It is not Microsoft production-signed.
Installing a certificate alone does not change that requirement. The setup EXE
is unsigned, and a clean install on a second PC has not been tested yet.
Read [driver signing explained](docs/SIGNING.md) before changing boot settings.

The release includes `SHA256SUMS.txt` so you can verify the EXE's download
fingerprint. It is a text file, not an installer.

<details>
<summary>Build, testing and source</summary>

```powershell
cargo fmt --all -- --check
cargo build --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --all-targets
```

The Windows setup source is in `app/native`, the native service is in
`crates/native-profile`, and the drivers are in `driver/windows`.
See [build status](docs/STATUS.md), [native playback results](docs/NATIVE_PLAYBACK_REPORT.md),
[the bridge interface](docs/DRIVER_IOCTL.md), [USB builds](docs/USB_FALLBACK.md),
and [brand assets](docs/BRANDING.md).

OpenLDAC's own code uses the [MIT license](LICENSE). Third-party components keep
their [existing licenses](docs/CODEC_LICENSES.md). Review diagnostic reports before
posting them, and follow the [security policy](SECURITY.md) for private reports.

</details>
