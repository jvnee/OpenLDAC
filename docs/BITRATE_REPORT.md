# LDAC bitrate on the UGREEN Barrot and WH-1000XM5

## Observed playback

Local playback on November 23, 2026 used the Barrot controller and the WH-1000XM5 at 48 kHz stereo.

| Session | Requested setting | Active LDAC mode | Sampled codec payload rates |
| --- | ---: | ---: | ---: |
| Reconnect test | 660 kbps, manual | 660 kbps | 660–665 kbps |
| Subsequent app session | 990 kbps, manual | 990 kbps | 988–996 kbps |
| Power-on and reconnect test | 990 kbps, manual | 990 kbps | 990.0 kbps over 10 seconds |

The listener confirmed that music started on power-on and resumed after turning the headset off for ten seconds, all within the same 990 kbps session. `OPENLDAC_STREAM` reports the active nominal mode, the ceiling derived from the media MTU, PCM input precision, and the optional three-second measurement of codec bytes submitted successfully to the controller. RTP and USB headers are excluded. That measurement cannot establish Bluetooth retransmission rates or how much data the headset ultimately rendered.

Sony specifies 990 kbps at 48 and 96 kHz and 909 kbps at 44.1 and 88.2 kHz. The live encoder in the current USB build uses 48 kHz. [Sony WH-1000XM5 help guide](https://helpguide.sony.net/mdr/wh1000xm5/v1/en/print.pdf)

## Investigation

| Hypothesis | Evidence and remaining verification |
| --- | --- |
| H1. Preset or adaptive ceiling | The 660 kbps session settings were `660 24 manual`. The 990 kbps session settings were `990 24 manual`. Auto was off in both. Current hysteresis steps down after two weak observations and up one tier after eight clear observations. |
| H2. Controller packet types or credits | Media connection setup requests HCI mask `0xcc18`, which leaves the EDR exclusion bits clear. The tested controller reported nine ACL buffers of 679 bytes. The diagnostics record available credits and completed ACL packets. Actual BR/EDR packet types and retransmissions still need a controller or air trace. |
| H3. MTU and packet packing | Earlier XM5 negotiation reported a peer media MTU of 895 bytes. The current engine caps its media MTU at 675 bytes. With a 13-byte RTP and payload header, two 330-byte LDAC frames fit at 990 kbps. The live session reported a 990 kbps ceiling. An Android golden trace is still needed for comparison. |
| H4. Encoder byte budget | The 48 kHz modes encode 128 stereo samples per frame using exactly 110, 220 or 330 bytes. That yields 330, 660 or 990 kbps respectively. The two observed send rates match their requested modes. |
| H5. Headset settings | The headset accepted 48 kHz LDAC in both runs. Sony Sound Connect quality and multipoint settings were not read or changed. |
| H6. Pacing | One clocked 660 kbps run logged 3,488 packets and zero clock resyncs. Capture queue drops, timing and activation of adaptation are separate from codec selection. A soak test at 990 kbps is still needed. |
| H7. Radio conditions | No controlled range or Wi-Fi coexistence test has been run for this report. |

## Diagnostics

Append `--diag` to a WinUSB `--avdtp` or `--pair` command with `--loopback`. The desktop app also enables these lines in its session log.

- `OPENLDAC_DIAG media` records the negotiated and used MTU and the requested HCI packet mask.
- `OPENLDAC_DIAG rate` records one- and ten-second codec-payload send rates, the active nominal mode, frames per media packet, available ACL credits, completed ACL packets, and observed controller flush events.
- `OPENLDAC_DIAG abr` records each adaptive controller ceiling change and the observation that triggered it. A manually selected ceiling remains separate from that adaptive limit.

These counters are from the PC’s path to its Bluetooth adapter. They do not represent a measured RF throughput, and some controllers do not report all flush activity.
