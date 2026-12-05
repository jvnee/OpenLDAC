<img src="docs/assets/hero.svg?v=20261205" width="100%" alt="The serein wordmark centered on white with a softly animated audio waveform.">

<p align="center">
  <a href="https://github.com/jvnee/serein/releases/latest"><img src="docs/assets/download.svg" width="265" height="59" alt="Download for Windows"></a>
  <a href="docs/SETUP.md"><img src="docs/assets/guide.svg" width="265" height="59" alt="Read the setup guide"></a>
</p>

<p align="center">
  <a href="#the-desktop-app">The app</a> ·
  <a href="#two-ways-to-listen">Setup</a> ·
  <a href="#codecs">Codecs</a> ·
  <a href="docs/COMPATIBILITY.md">Compatibility</a>
</p>

serein sends Windows audio to your Bluetooth headphones, with control over the
codec and listening settings. Native playback keeps Windows Bluetooth available
and runs through a background service, so the app can stay closed. A separate
USB mode takes over one supported adapter.

**Windows 11 x64 preview.** Preview 4 includes the current desktop app, native playback setup and USB playback app. Native playback requires Test Mode and Secure Boot off. USB playback needs a supported adapter and administrator approval to take it over. [Read before installing](docs/SIGNING.md).

## The desktop app

Choose dark, light or your Windows theme. Playback stays on one page, with
live codec bitrate measured over one second, sample rate and the controls you use while listening.
Settings holds the equalizer, connection setup and support tools.

These screens show the current interface with example readings. Noise controls
have been tested with the Sony WH-1000XM5; availability depends on the headphone
and playback mode.

<img src="docs/assets/desktop-playback-light.png" width="100%" alt="The serein desktop in white, showing quality, noise control and audio format settings. A demonstration view with example readings.">

<details>
<summary>Compare the dark and light themes</summary>
<br>

<img src="docs/assets/desktop-themes.png" width="100%" alt="The serein playback controls in dark and white themes.">

[Dark theme](docs/assets/desktop-playback-dark.png) · [Light theme](docs/assets/desktop-playback-light.png)

</details>

### Tune your listening

The next build includes a parametric equalizer with up to twenty filters,
headroom control, bypass, and preset exchange with Equalizer APO. The graph
previews your curve; Apply sends it to playback. Native EQ keeps working with
the window closed. [Equalizer details](docs/EQUALIZER.md).

<img src="docs/assets/equalizer.svg" width="100%" alt="Parametric EQ with up to twenty filters. The animated curve illustrates the editor; it is not a headphone measurement.">

<details>
<summary>See the equalizer editor</summary>
<br>

<img src="docs/assets/desktop-equalizer-light.png" width="100%" alt="The actual next-build equalizer editor in white, rendered with a flat demonstration preset.">

[Dark editor](docs/assets/desktop-equalizer-dark.png) · [Light editor](docs/assets/desktop-equalizer-light.png)

</details>

### Keep playback comfortable

The next build also adds:

- Adaptive LDAC that backs off under a struggling link and raises quality after recovery.
- Quality, audio format and buffering preferences saved for each headphone.
- A compact tray panel for quick changes, without reopening the full window.
- Battery readings where the device exposes them, plus supported headphone controls.
- Playback reports you can review before sharing when a device is silent or cuts out.

See [playback settings](docs/PLAYBACK.md) for tested behavior and remaining limits.
These controls are not yet in the published preview installer.

<img src="docs/assets/adaptive.svg" width="100%" alt="An illustrated LDAC quality sequence: High, Balanced, Low, then gradual recovery. This is an animation of the policy, not live telemetry.">

## Two ways to listen

<img src="docs/assets/playback-paths.svg" width="100%" alt="Native keeps Windows Bluetooth in charge. USB captures Windows output and controls one supported adapter.">

| | Native playback | USB playback |
| --- | --- | --- |
| With the window closed | The Windows service continues playback | The USB player continues in the tray |
| Setup | Test-signed native drivers; Test Mode and Secure Boot off | Supported USB radio; no serein native driver or Test Mode needed |
| Start here | [Native setup](docs/SETUP.md) | [USB setup](docs/USB_SETUP.md) |

For native playback, pair your headphones in Windows, install the native preview,
and choose its output in Windows Sound. Once configured, turn on your headphones
and play music. You do not need to open the app for each session. Windows volume
and mute work with that output.

USB playback disconnects other devices using the selected adapter. Stopping USB
playback restores its Windows driver. The next desktop bundle includes mode
switching; older downloads must be restored before changing playback paths.

<details>
<summary>Native setup and audio flow</summary>
<br>

<img src="docs/assets/setup-steps.svg" width="100%" alt="Native setup: pair in Windows, install native playback and choose its Windows audio output.">

<img src="docs/assets/connection.svg" width="100%" alt="An animated illustration of native audio moving from Windows through serein and Windows Bluetooth to headphones. Not live status.">

</details>

## Codecs

Codec support depends on the headphone, encoder and playback path. The current
native download uses LDAC at the 990 kbps preset. The table below describes the
next build; it does not promise that every format works with every device.

<img src="docs/assets/codecs.svg" width="100%" alt="Next-build codec overview: LDAC, SBC, experimental AAC, aptX, LHDC V5 and USB Opus. The support table gives testing limits.">

<details>
<summary>Codec support and test results</summary>
<br>

| Codec | Native | USB | Evidence |
| --- | --- | --- | --- |
| LDAC | Yes | Yes | Listening tested; Sony AOSP and serenecore encoders. New USB format controls still need acceptance. |
| SBC | Yes | Yes | Listening tested. High bitpool overrides can cause silence or jitter on some receivers. |
| SBC XQ | Experimental | Experimental | Dual-channel SBC. Receiver behavior varies with bitpool. |
| AAC-LC | Experimental | Not available | Native playback around 154 kbps passed an XM5 listening check. Higher targets remain under test. |
| aptX / aptX HD | Experimental | Experimental | Independently decoded offline; compatible receiver tests pending. |
| LHDC V5 | Experimental | Experimental | Offline checks through 192 kHz; physical receiver tests pending. |
| Opus Android / PipeWire | Not available | Experimental | Offline encode/decode checks; physical receiver tests pending. |

</details>

[Formats, bitrates and test notes](docs/CODECS.md) · [Codec sources and licenses](docs/CODEC_LICENSES.md)

LDAC is lossy, including at its highest preset. A higher sample rate or PCM bit
depth cannot recover detail missing from the source.

## Will it work with my headphones?

The most-tested combination is the Sony WH-1000XM5 with a UGREEN Barrot
`33FA:0010` adapter. Native listening checks covered Windows volume/mute,
headphone gestures, battery, Sony noise controls and recovery after service
restart, adapter removal and sleep/wake.

Native playback uses the installed Windows radio driver, including on laptops.
The next USB build has a shared catalog of 22 controller identities, including
selected Intel and Realtek onboard radios. Each added family still needs
physical testing; the catalog enables guarded connection attempts.

Read the [compatibility notes](docs/COMPATIBILITY.md) before choosing a download.
If playback fails, try a safe preset and use the app's report. Add your headphone
model, radio hardware ID and what you heard, then review it before sharing a
[compatibility report](https://github.com/jvnee/serein/issues/new?template=compatibility.yml).

For cutouts or silence, start with the [short troubleshooting guide](docs/TROUBLESHOOTING.md).

<details>
<summary>Build and contribute</summary>
<br>

```powershell
cargo fmt --all -- --check
cargo build --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --all-targets
```

The desktop apps are in `app`, the native service is in `crates/native-profile`,
and the drivers are in `driver/windows`. See [build status](docs/STATUS.md),
[feature status](docs/FEATURE_STATUS.md) and the [driver interface](docs/DRIVER_IOCTL.md).

Issues and pull requests are welcome. Report security concerns privately using
[SECURITY.md](SECURITY.md). serein's own code uses the [MIT license](LICENSE);
third-party components retain their [own licenses](docs/CODEC_LICENSES.md).

</details>
