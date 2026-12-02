<p align="center"><img src="docs/assets/hero.svg" width="100%" alt="serein. LDAC audio for Windows. Pair your headphones and leave the app closed."></p>

<p align="center">
  <a href="https://github.com/jvnee/serein/releases/latest"><img src="docs/assets/download.svg" width="282" height="66" alt="Download for Windows"></a>
  <a href="docs/SETUP.md"><img src="docs/assets/guide.svg" width="282" height="66" alt="Installation guide"></a>
</p>

<p align="center">Windows 11 x64 · experimental native driver · Test Mode required</p>

serein sends Windows audio to LDAC headphones. Set it up once, choose
**the installed headphone output** in Windows Sound, then turn your headphones on to
listen. The background service reconnects with the app closed. Your Bluetooth
adapter stays on its Windows driver.

## Features

- The native service starts with Windows and reconnects when your headphones turn on.
- Windows volume and mute work with the serein output.
- Open setup, diagnostics and update checks from the tray. Exiting the app leaves playback running.
- Read service status and recent playback events. Copyable reports remove Bluetooth addresses and user-folder names.
- The tray app checks GitHub for updates on launch and once a day.
- The native installer keeps Windows Bluetooth pairing. A separate USB app offers experimental codec choices through WinUSB.

The local build adds adaptive native LDAC, per-device quality and latency
preferences, a compact tray panel and reviewable compatibility reports.
See [playback settings](docs/PLAYBACK.md) for behavior and testing limits. These
changes are not yet in the published installer.

<details>
<summary>See the Windows app</summary>

<p align="center"><img src="docs/assets/serein-playback.png" width="680" alt="serein development app showing native LDAC playback and quality controls."></p>

This is the local development app. Its controls and measured playback view are
not yet in the published installer. The waveform is decorative.

</details>

## Setup

<img src="docs/assets/setup-steps.svg" width="100%" alt="Pair in Windows, install serein, then choose the serein audio output.">

1. Prepare [Windows Test Mode](docs/SETUP.md#1-prepare-windows).
2. Pair your LDAC headphones in Windows Bluetooth.
3. Run the [latest setup EXE](https://github.com/jvnee/serein/releases/latest), select your headphones, accept the test-certificate notice, and install.
4. Choose **the installed headphone output** in Windows Sound. Play music.

The project is now named serein. Existing downloads and Windows outputs can
still carry the earlier name while the replacement builds complete testing.

After setup, the desktop app can stay closed. To remove playback, run the EXE,
choose **Remove playback**, and restart. The [full guide](docs/SETUP.md) covers
installation, removal, signing requirements and troubleshooting.

## Codecs

<img src="docs/assets/codecs.svg" width="100%" alt="Native playback uses LDAC. The separate USB build also implements SBC, SBC XQ, aptX, aptX HD, and two Opus Bluetooth formats.">

| Codec | Native installer | USB app | Current format |
| --- | --- | --- | --- |
| **LDAC** | Tested | Tested | Native: 990 kbps preset, 48 kHz stereo. USB: 330 / 660 / 990 kbps, 48 kHz. |
| SBC | — | Tested on two devices; experimental | 48 kHz; configurable blocks, subbands, allocation and live bitpool. |
| SBC XQ | — | Implemented, experimental | 48 kHz dual channel; bitpool 38 targets 492 kbps. Clamped to the receiver limit unless overridden. |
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
[compatibility report](https://github.com/jvnee/serein/issues/new?template=compatibility.yml).

## How it works

<img src="docs/assets/connection.svg" width="100%" alt="Windows audio passes through the serein service and Windows Bluetooth to your headphones. Illustrated connection flow, not live status.">

Windows sends sound to the serein audio output. The background service captures
that output, encodes LDAC, and sends it through serein's Bluetooth audio profile.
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

serein's own code uses the [MIT license](LICENSE). Third-party components keep
their [existing licenses](docs/CODEC_LICENSES.md). Review diagnostic reports before
posting them, and follow the [security policy](SECURITY.md) for private reports.

</details>
