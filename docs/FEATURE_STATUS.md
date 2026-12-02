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

The local app also has confirmed Sony WH-1000XM5 ANC and Ambient switching over
a separate Bluetooth control channel. The buttons use the state reported by the
headphones. Voice comparison, audio-path details and support tools are under
Settings; the main page keeps the playback controls.

## Other codecs and tools

The local native build adds experimental SBC, dual-channel SBC XQ, AAC-LC,
aptX and aptX HD. Native aptX negotiation, packet boundaries and capability
rejection have automated coverage. The shared encoder's classic and HD output
decoded independently with correct sample counts, tone levels and frequencies.
No aptX-capable Bluetooth receiver has been physically tested.
SBC has live bitpool controls; AAC probes the Windows encoder and selects up to
320 kbps within the receiver's advertised ceiling. These paths have automated
negotiation and packet tests. Native SBC music at bitpool 27 and 53 passed on the
XM5 after correcting the negotiated override range. AAC passes independent
decoding at 96, 128, 160, 192, 256 and 320 kbps on the test PC. An XM5 AAC tone
test also passed after the transport correction. Sustained XM5 music was steady
at 96 kbps but interrupted at 192 and 320 kbps with a negotiated 440-byte media
packet limit. Sending configuration with every frame did not fix 192 kbps.
Clean delivery counters do not establish a listening pass. The USB source now requests the explicit SBC
override range during negotiation; that change still needs hardware acceptance.
See [playback settings](PLAYBACK.md) for limits and format behavior.

The separate USB app implements the codecs listed in the README. LHDC V5,
aptX Adaptive/LL, aptX LL, FastStream, LC3, LE Audio and Auracast are not implemented.
Update checks open the official download page; they do not install drivers
silently. Windows manages AFH. The native diagnostic viewer exposes profile
events, without raw HCI capture or radio controls.
