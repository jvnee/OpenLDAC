<p align="center">
  <img src="docs/assets/hero.svg" width="100%" alt="OpenLDAC. Your headphones. Windows. LDAC. Turn them on. Keep the app closed.">
</p>

<p align="center">
  <a href="https://github.com/jvnee/OpenLDAC/releases/tag/v0.1.0-preview.3"><img src="docs/assets/download.svg" width="282" height="66" alt="Download the Windows preview"></a>
  <a href="docs/SETUP.md"><img src="docs/assets/guide.svg" width="282" height="66" alt="Read the setup guide"></a>
</p>

<p align="center">Windows 11 x64 · native preview · Test Mode required</p>

OpenLDAC sends Windows audio to LDAC headphones. Install the native preview, choose
**Headphones (OpenLDAC Audio)** in Windows Sound, and turn your headphones on.
The background service reconnects with the desktop app closed.

This is an experimental driver release. The WH-1000XM5 and UGREEN Barrot
`33FA:0010` passed music playback at the 990 kbps preset, Windows volume and mute,
headset power-cycle reconnect, and playback after a Windows restart. Other
headphones and laptop radios are experimental. A clean install with the new
setup EXE on a second PC has not been tested.

## How it works

<img src="docs/assets/connection.svg" width="100%" alt="Windows audio flows through the OpenLDAC background service and native Windows Bluetooth profile to the headphones. This animation is a diagram, not live telemetry.">

Your music goes to the OpenLDAC Windows audio output. A background service
captures that output, encodes LDAC, and sends it through the native Bluetooth
audio profile. Windows keeps its Bluetooth radio driver and pairing.

The service starts with Windows. Once setup is done, you do not need to keep the
app open or approve an administrator prompt each time you listen. Windows volume
and mute work. LDAC is lossy, including at 990 kbps.

## Setup

<img src="docs/assets/setup-steps.svg" width="100%" alt="Pair in Windows, install native playback, then choose OpenLDAC Audio. Illustrated setup guide.">

1. Read the [Test Mode requirements](docs/SETUP.md#1-prepare-windows).
2. Pair your headphones in Windows Bluetooth.
3. Run the [setup EXE](https://github.com/jvnee/OpenLDAC/releases/tag/v0.1.0-preview.3),
   select your headphones, accept the test-certificate notice, and install.
4. Select **Headphones (OpenLDAC Audio)** in Windows Sound and play music.

After that, turn your headphones on normally. The background service handles the
connection. To remove it, open the same EXE, choose **Remove playback**, and restart.

The [full guide](docs/SETUP.md) covers boot settings, installation, removal and
troubleshooting. The setup EXE includes the driver files and service; you do not
need Rust, the WDK, or a separate driver download.

<details>
<summary>See the setup window</summary>

<p align="center"><img src="docs/assets/setup-window-v3.png" width="680" alt="The installed OpenLDAC native playback view, exported by the Windows application."></p>

The numbers in setup describe the configured preset and tested format. They are
not a live bitrate meter.

</details>

## Two playback paths

<img src="docs/assets/playback-paths.svg" width="100%" alt="Native playback keeps Windows Bluetooth and currently needs Test Mode with Secure Boot off. The older USB fallback assigns the radio to WinUSB and can use Secure Boot.">

The setup EXE installs native playback. The [older USB app](docs/USB_FALLBACK.md)
is also in the source tree. It takes over the adapter with WinUSB and restores it
when playback ends. Use one path at a time.

## Headphones and adapters

Choose a paired Classic Bluetooth audio device in setup. OpenLDAC checks the
headset's advertised codec capabilities before sending media. The native path
works through the Windows radio driver, so it has no USB chip allowlist.

| | Current status |
| --- | --- |
| Sony WH-1000XM5 + UGREEN Barrot `33FA:0010` | Tested at 48 kHz stereo, 990 preset, including reconnect and playback after restart. |
| Other headphones or speakers with LDAC | Generic selection and A2DP binding implemented. Physical testing needed. |
| Laptop Bluetooth from Intel, Realtek, MediaTek, Qualcomm, and other vendors | Uses the installed Windows Bluetooth driver. Compatibility still needs testing on each radio/driver combination. |
| Headphones without LDAC | Keep the original Windows audio driver. The native preview does not encode AAC, SBC, or aptX. |

Only one native headset can be bound at a time in this preview. Check the exact
headphone model's codec support; a brand name does not establish LDAC support.
See the [compatibility notes](docs/COMPATIBILITY.md).

## What still needs work

The native service currently uses a fixed 990 kbps preset. Native quality
selection, automatic bitrate adjustment, battery telemetry, sleep/resume,
multiple headsets, and other native codecs remain open. The older USB fallback
has a separate GUI and experimental SBC/aptX encoders; those controls do not
configure the native service.

The drivers are locally test-signed. Importing a certificate does not make them
Microsoft-signed or grant an unlimited software license. Turning Test Mode off
can prevent these drivers from loading after restart. Read
[driver signing explained](docs/SIGNING.md) before changing that setting.

## The marks

<img src="docs/assets/brand-study.svg" width="100%" alt="OpenLDAC signal and layered glass marks, drawn as animated vectors.">

The layered mark is a clean SVG drawing. The waveform is decorative branding,
not an audio-level meter. Both animations respect reduced-motion preferences.
The app can animate its running taskbar icon; a pinned icon stays static while
the app is closed.

## Build and contribute

The native pieces are in `driver/windows`, `crates/native-profile`, and
`app/native`. The driver uses WDF and Windows Bluetooth profile interfaces.
The service uses a dedicated WASAPI output, buffered capture, and LDAC encoding
on a separate thread from Bluetooth delivery.

```powershell
cargo fmt --all -- --check
cargo build --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --all-targets
```

See [build status](docs/STATUS.md), [native playback results](docs/NATIVE_PLAYBACK_REPORT.md),
[the bridge ABI](docs/DRIVER_IOCTL.md), and [USB fallback instructions](docs/USB_FALLBACK.md).
Report compatibility results in [Issues](https://github.com/jvnee/OpenLDAC/issues),
with personal details removed from logs.

OpenLDAC's own code is [MIT licensed](LICENSE). Optional third-party codecs keep
their [existing licenses](docs/CODEC_LICENSES.md). The native preview does not
bundle those codec DLLs.
