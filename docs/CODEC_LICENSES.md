# Codec sources and licenses

serein’s LDAC encoder is implemented in [ldac-core](../crates/ldac-core). The application does not link AOSP libldac or the independent LDAC decoder. They are reference and test tools. See the [bitstream notes](LDAC_BITSTREAM.md) for the division between reference measurements and the encoder.

The optional USB fallback build loads its third-party encoders as separate DLLs.

| DLL | Code | Source and terms |
| --- | --- | --- |
| `openldac-sbc.dll` | Google libSBC with the serein wrapper | [Apache 2.0 source and license](../vendor/sbc) |
| `openldac-aptx.dll` | libfreeaptx | [LGPL 2.1-or-later source and license](../vendor/aptx) |
| `openldac-opus.dll` | Xiph.Org libopus 1.6.1 with the serein wrapper | [BSD license and verified source build](../vendor/opus) |

The published native Windows release uses the project's LDAC encoder. The local
development build also uses `openldac-sbc.dll` for native SBC and SBC XQ, with its
Apache 2.0 notice included in the package. Native aptX and aptX HD optionally use
the same separate libfreeaptx DLL as the USB app. The native build's `-AptxEncoder`
option includes the DLL, LGPL license and corresponding source in the payload.
The installer copies the DLL into its protected service directory.
AAC-LC uses the Windows Media Foundation
encoder installed with Windows; serein does not redistribute that encoder.
The USB ZIP includes the licenses and libfreeaptx source alongside
the runtime. To use a modified libfreeaptx, rebuild its DLL and run playback setup
from that bundle so its protected runtime is updated. The codec names identify
formats and do not imply endorsement by their trademark owners.

[Rust dependency notices](../release/THIRD_PARTY_NOTICES.txt) contain the license
texts from the pinned dependency versions. They are embedded in the native setup
EXE and included in the USB ZIP. Public upstream copyright notices are retained.
