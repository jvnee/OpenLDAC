# Codec sources and licenses

OpenLDAC’s LDAC encoder is implemented in [ldac-core](../crates/ldac-core). The application does not link AOSP libldac or the independent LDAC decoder. They are reference and test tools. See the [bitstream notes](LDAC_BITSTREAM.md) for the division between reference measurements and the encoder.

The optional USB fallback build loads its third-party encoders as separate DLLs.

| DLL | Code | Source and terms |
| --- | --- | --- |
| `openldac-sbc.dll` | Google libSBC with the OpenLDAC wrapper | [Apache 2.0 source and license](../vendor/sbc) |
| `openldac-aptx.dll` | libfreeaptx | [LGPL 2.1-or-later source and license](../vendor/aptx) |
| `openldac-opus.dll` | Xiph.Org libopus 1.6.1 with the OpenLDAC wrapper | [BSD license and verified source build](../vendor/opus) |

The native Windows release uses the project's LDAC encoder and does not load
these DLLs. The USB ZIP includes the licenses and libfreeaptx source alongside
the runtime. To use a modified libfreeaptx, rebuild its DLL and run playback setup
from that bundle so its protected runtime is updated. The codec names identify
formats and do not imply endorsement by their trademark owners.

[Rust dependency notices](../release/THIRD_PARTY_NOTICES.txt) contain the license
texts from the pinned dependency versions. They are embedded in the native setup
EXE and included in the USB ZIP. Public upstream copyright notices are retained.
