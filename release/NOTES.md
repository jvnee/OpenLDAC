# OpenLDAC 0.1.0 preview 3

Native LDAC playback with the app closed. Windows keeps control of the Bluetooth
adapter, and OpenLDAC's background service reconnects when the headphones turn on.

Download `OpenLDAC-Setup-0.1.0-preview.3.exe` and follow the
[setup guide](https://github.com/jvnee/OpenLDAC/blob/main/docs/SETUP.md).
Compare its SHA-256 with `SHA256SUMS.txt` before running it.

## Changed in preview 3

- Redrew the waveform and layered-glass marks as clean vectors.
- Added smooth decorative animation to the app header and running taskbar icon.
- Respected Windows' animation preference and stopped motion when the window closes.
- Rebalanced the app header, button row, and README artwork.
- Made the connection diagram headphone-neutral.
- Hid completed installation controls when native playback is already installed.

Pinned icons stay static when the app is closed. The animated mark is branding,
not a microphone or audio-level display. The Bluetooth service and driver binaries
are unchanged from preview 2.

## Included

- One EXE containing the native audio profile, OpenLDAC audio output, and service.
- A paired-headphone picker that shows the associated Windows Bluetooth adapter.
- Generic Classic A2DP Audio Sink binding, with LDAC capability negotiation.
- 990 kbps LDAC preset. Native playback tested at 48 kHz stereo.
- Windows volume and mute, automatic headset reconnect, and service startup with
  Windows.
- A removal option that restores the original Windows audio profile.

The XM5 and UGREEN Barrot `33FA:0010` passed music, volume/mute, headset power-cycle
and playback after a Windows restart. Other brands and laptop radios have not had
physical tests. Generic binding is implemented, but does not establish that every
LDAC headset will work.

## Before installing

This is an experimental, test-signed driver build for Windows 11 x64.
It requires Windows Test Mode and administrator approval for setup.
The EXE itself is unsigned. A clean install and removal with this new installer
on a second PC have not yet been tested.

The native service uses a fixed 990 preset. Other codecs, a native bitrate picker,
automatic quality adjustment, battery telemetry, sleep/resume acceptance, and
multiple simultaneous native headsets remain open. LDAC is lossy at every preset.

The installer does not change boot policy, disable antivirus, or replace the
Bluetooth radio driver. Its test certificates and staged driver packages remain
after removal; restart before cleaning those up. Read the
[signing explanation](https://github.com/jvnee/OpenLDAC/blob/main/docs/SIGNING.md)
before changing Test Mode or Secure Boot.
