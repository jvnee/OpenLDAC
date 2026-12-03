# AAC encoder

The optional native AAC backend uses FDK-AAC 2.0.3 from
[mstorsjo/fdk-aac](https://github.com/mstorsjo/fdk-aac/tree/v2.0.3).
The build verifies the upstream archive SHA-256:
`8b73e924bd9f12ea0dd1d809e5acd6805e82dc184bc55e99f7964f6850e378ef`.

`serein-aac.cpp` is serein's separate C ABI adapter. The upstream source is
unmodified. The adapter selects AAC-LC, 48 kHz stereo, CBR and afterburner quality,
and exposes peak-bitrate control. Rust calculates the budget from the negotiated
media MTU, including RTP and the largest in-band LATM header. Oversized output is
rejected before transmission.

Build with `tools/build-aac.ps1 -OutputDirectory <folder> -Zig <zig.exe>`.
Keep `aac-source` and `AAC-LICENSE.txt` with the resulting DLL when packaging it.
The source folder includes the complete upstream archive and this adapter.

FDK-AAC uses the terms in [NOTICE](NOTICE), which must remain in binary and source
distributions. Those terms grant copyright permission but do not grant a patent
license. The adapter is covered by serein's MIT license.
