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

On the WH-1000XM5/UGREEN Barrot combination, live quality changes matched
330/660/990 kbps. Format checks covered 44.1/48/88.2/96 kHz, and a full-minute
990 kbps listening repeat was steady with clean buffer counters. Automatic
quality dropped to 330 kbps under a weak link and playback recovered when the
listener returned. Quality then rose to 660 kbps with clean measured windows.
Stable, Balanced and Responsive latency presets passed longer listening checks
on this combination, with no reported clicks after the initial setting-change gap.

The current local build passed Windows volume/mute, headset pause/next/previous,
battery display, service restart, active and paused adapter removal, and
sleep/resume checks. Recovery worked with the desktop app closed and the headset
left powered on. These results cover this hardware combination; other headphones
and radios need physical testing.

The next local build adds an optional Sony AOSP LDAC backend, guided stability
trials, automatic Windows output switching and global shortcuts. These additions
pass offline tests. The Sony adapter matches upstream bytes in the tested
sample-rate/quality cases, including live tier changes. New desktop controls and
Sony receiver playback still need acceptance before the release is updated.
Output switching and shortcuts are opt-in and require the tray helper; the
playback service continues to work with the desktop app exited.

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
SBC has live bitpool controls. Native SBC music at bitpool 27 and 53 passed on
the XM5 after correcting the negotiated override range. AAC now uses FDK-AAC
with average and peak limits that keep each access unit within one media packet.
The earlier Windows encoder was steady at 96 kbps but failed at higher rates;
forcing fragmentation at 96 kbps also failed. A peak-limited FDK prototype at
128 kbps passed a listening check. The new packet-budget fixtures independently
decode with exact sample counts at four packet limits, using tone and complex
audio. The 154 kbps target for a 440-byte channel still needs receiver acceptance.
Clean delivery counters alone do not establish a listening pass.

Native SBC XQ at bitpool 27 became steady after startup jitters. At bitpool 38,
the listener heard jitters and a major lag despite clean send counters. The
higher-rate XQ setting has not passed receiver acceptance.
The USB source now requests the explicit SBC
override range during negotiation; that change still needs hardware acceptance.
See [playback settings](PLAYBACK.md) for limits and format behavior.

The local native and USB paths now include an experimental LHDC V5 implementation
at 400 kbps, 48 kHz stereo, with 16/24-bit encoder input. It is selected explicitly
and requires matching receiver capabilities. Negotiation, packet-boundary and
independent decoding checks pass for both input depths. The round trip checked
sample counts, tones and channel separation, accounting for the decoder's own
documented gain. No physical LHDC receiver has been tested. V3/V4 and lossless
extensions are excluded.
The separate USB app implements the other codecs listed in the README.
aptX Adaptive/LL, aptX LL, FastStream, LC3, LE Audio and Auracast are not implemented.
Update checks open the official download page; they do not install drivers
silently. Windows manages AFH. The native diagnostic viewer exposes profile
events, without raw HCI capture or radio controls.
