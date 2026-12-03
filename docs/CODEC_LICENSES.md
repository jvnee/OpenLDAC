# Codec sources and licenses

serein's independent LDAC encoder is implemented in [ldac-core](../crates/ldac-core).
The local native build also has an optional Sony AOSP LDAC backend, selected in
Settings. The independent LDAC decoder remains a test tool. See the
[bitstream notes](LDAC_BITSTREAM.md) for the independent encoder's limits.

The optional USB fallback build loads its third-party encoders as separate DLLs.

| DLL | Code | Source and terms |
| --- | --- | --- |
| `openldac-sbc.dll` | Google libSBC with the serein wrapper | [Apache 2.0 source and license](../vendor/sbc) |
| `openldac-aptx.dll` | libfreeaptx | [LGPL 2.1-or-later source and license](../vendor/aptx) |
| `openldac-opus.dll` | Xiph.Org libopus 1.6.1 with the serein wrapper | [BSD license and verified source build](../vendor/opus) |
| `serein-sony-ldac.dll` | Sony AOSP libldac with a separate serein adapter | [Apache 2.0 license, notices and pinned source](../vendor/sony-ldac) |
| `serein-aac.dll` | FDK-AAC 2.0.3 with a separate serein adapter | [FDK-AAC terms and complete source bundle](../vendor/fdk-aac) |
| `serein-lhdc-v5.dll` | Portable LHDC V5 encoder with a separate serein adapter | [Apache 2.0 and KISS FFT BSD-3-Clause notices, pinned source](../vendor/lhdc-v5) |

The published native Windows release uses the project's LDAC encoder. The local
development build also uses `openldac-sbc.dll` for native SBC and SBC XQ, with its
Apache 2.0 notice included in the package. Native aptX and aptX HD optionally use
the same separate libfreeaptx DLL as the USB app. The native build's `-AptxEncoder`
option includes the DLL, LGPL license and corresponding source in the payload.
The installer copies the DLL into its protected service directory.
Native AAC playback now uses the optional peak-limited FDK-AAC backend. Its
license and complete upstream source archive accompany the DLL. FDK's copyright
license does not grant a patent license; retain its full notice. The Windows
Media Foundation encoder remains available to offline diagnostic tools and is
not redistributed.
The optional native `-LhdcEncoder` and USB `-IncludeLhdc` builds retain the LHDC
license, KISS FFT notice, complete upstream source archive and adapter source.
This initial implementation uses lossy V5 frames only. It makes no LHDC
certification claim and does not enable lossless extensions.
The USB ZIP includes the licenses and libfreeaptx source alongside
the runtime. To use a modified libfreeaptx, rebuild its DLL and run playback setup
from that bundle so its protected runtime is updated. The codec names identify
formats and do not imply endorsement by their trademark owners.

[Rust dependency notices](../release/THIRD_PARTY_NOTICES.txt) contain the license
texts from the pinned dependency versions. They are embedded in the native setup
EXE and included in the USB ZIP. Public upstream copyright notices are retained.
