# Feature status

The published installer is `v0.1.0-preview.4`. It uses the 990 kbps LDAC preset.
Source changes are tested locally before the release files are replaced.

## Native Windows playback

The local build adds automatic LDAC quality, manual quality selection, saved
device preferences, latency presets and playback controls in a compact tray panel.
Audio-format controls select capture rate and pre-encoding PCM depth. A separate
voice-bandwidth comparison filters to mono while keeping the LDAC transport.
Automatic quality responds to delivery delays and buffer interruptions. Windows
does not expose signal strength through this profile. See [playback settings](PLAYBACK.md).

The desktop app reads the Windows battery report and completed three-second
throughput measurements. Compatibility reports can be reviewed, copied or saved;
sharing is optional. The controls communicate with the installed service without
an administrator prompt. Setup and removal still require administrator access.

These additions have automated coverage. Live 660/990 kbps quality selection and
ordinary-user control access passed locally. Automatic quality reduction under
pressure and longer listening with each latency preset remain open. The older native playback build
passed Windows volume/mute, headset media controls, service restart, adapter
removal and sleep/resume checks on the WH-1000XM5/UGREEN Barrot combination.
Other headphones and radios need physical testing.

## Other codecs and tools

The separate USB app implements the codecs listed in the README. AAC, LHDC V5,
aptX Adaptive/LL, aptX LL, FastStream, LC3, LE Audio and Auracast are not implemented.
Update checks open the official download page; they do not install drivers
silently. Windows manages AFH. The native diagnostic viewer exposes profile
events, without raw HCI capture or radio controls.
