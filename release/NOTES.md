# serein 0.1.0 preview 4

Experimental native LDAC playback for Windows 11 x64. This build still requires
Test Mode with Secure Boot off; the drivers are locally test-signed and the EXE
is unsigned. The green Latest badge identifies the current download, not a
Microsoft production signature.

## Downloads

- **Native setup EXE**: native LDAC. Keeps the Windows Bluetooth
  radio driver, pairing and app-closed playback. Start here.
- **USB app ZIP**: separate experimental USB app with LDAC,
  SBC, SBC XQ, aptX, aptX HD, Opus Android and Opus PipeWire. Requires WinUSB
  takeover. Do not run its driver handoff while native playback is installed.
- **SETUP.md**: the native setup and removal guide.
- **SHA256SUMS.txt**: download fingerprints for both packages.

The project is now named serein. Existing packages retain their earlier branding
until the replacement builds complete acceptance testing.

## Changes

- Repackaged the native installer to remove personal source and symbol build
  paths from driver metadata. The drivers' executable sections and audio service
  are unchanged. Local test certificates and checksums were regenerated.
  Cancellation and rundown fixes in the source still need hardware acceptance
  before being included in a native download.

- Tested XM5 USB SBC joint stereo and dual channel at bitpool 27. Dual-channel
  music was steady at about 360 kbps. The higher-rate XQ preset remains
  experimental; the normal path respects the receiver's advertised limit.

- Removed a redundant dual-channel encoder pass that accessed beyond its
  scale-factor arrays. Independent FFmpeg checks passed for dual-channel,
  stereo and joint-stereo fixtures. The app explains how to return to ordinary
  SBC if experimental dual-channel playback is distorted.

- Fixed a slider hover/drag crash caused by WPF freezing a shared template
  transform. Added a regression test that reproduces the frozen-transform case.

- Fixed SBC capture overruns by separating WASAPI polling from codec packet
  timing, requesting a larger capture buffer and scoping finer Windows timing to
  playback. Soundcore Mini 3 SBC music passed a 60-second listening test with the
  UGREEN Barrot adapter. This change is in the USB package; the native installer
  remains unchanged.
- The override remains opt-in, and the UI explains that a transmitted
  bitrate does not confirm audible playback above the device's advertised limit.

- Updated the USB app in this release with SBC block size, subbands,
  Loudness/SNR allocation, a live bitpool slider and a device-maximum override.
  Reconnect after changing format options or enabling the override. Receiver,
  encoder and packet-size limits are shown separately. The native installer is
  unchanged by this USB update.
- Refined the bitpool slider with continuous motion, a larger grab area,
  interruptible hover/drag feedback and throttled settings writes. Stereo/joint
  stereo with eight subbands can reach bitpool 250 when the connection allows it;
  dual channel is limited to 128. Values above the receiver's advertised maximum
  remain experimental.

- Added the native tray menu, diagnostics viewer and daily GitHub update checks.
- Added Android and PipeWire Opus negotiation, packetization and a libopus encoder
  to the separate USB build. Both formats use 48 kHz stereo, 20 ms and 256 kbps CBR.
- Corrected codec-specific rate reporting and source capability responses.
- Removed local build paths from the release engines and stripped debug symbols.
- Added binary privacy checks and diagnostic address/path redaction.
- Reworked the README codec showcase and compatibility information.

All Rust tests and strict lint checks passed. The Opus DLL encoded and decoded 50
stereo packets with channel-isolation and invalid-input checks. Its Bluetooth
formats have not had a physical receiver test. The kernel driver binaries are
unchanged. The service was rebuilt with private source paths remapped.

Native LDAC remains fixed at its 990 preset. The existing WH-1000XM5/UGREEN Barrot
music, volume/mute and reconnect tests are the only confirmed hardware combination.
Other LDAC devices and Windows laptop radios use generic discovery and binding;
this does not establish compatibility with every chip or headset.

[Setup guide](https://github.com/jvnee/serein/blob/main/docs/SETUP.md) ·
[Compatibility](https://github.com/jvnee/serein/blob/main/docs/COMPATIBILITY.md) ·
[Third-party codec sources](https://github.com/jvnee/serein/blob/main/docs/CODEC_LICENSES.md)
