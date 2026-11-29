# Feature status

The native installer currently encodes LDAC at its 990 preset. Other implemented
codec choices belong to the separate USB app; see the codec table in the README.

AAC, LHDC V5, aptX Adaptive, aptX Adaptive LL, aptX LL, FastStream, LC3, LE Audio
and Auracast are not implemented. The native bitrate picker, adaptive native LDAC
quality, battery telemetry and silent driver updates remain open.

Native headset play/pause/track gestures and sleep/resume still need acceptance
tests. Update checks notify and open the official download page. They do not run
downloaded code silently. The native diagnostic viewer reads profile-level
Windows events; Windows manages AFH, and raw HCI capture is not exposed there.

Only the WH-1000XM5 and UGREEN Barrot combination has passed the native listening
tests. Other headsets and radios need physical testing.
