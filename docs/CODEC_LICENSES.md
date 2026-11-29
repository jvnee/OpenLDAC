# Codec sources and licenses

OpenLDAC’s LDAC encoder is implemented in [ldac-core](../crates/ldac-core). The application does not link AOSP libldac or the independent LDAC decoder. They are reference and test tools. See the [bitstream notes](LDAC_BITSTREAM.md) for the division between reference measurements and the encoder.

The optional USB fallback build can include two separately loaded DLLs.

| DLL | Code | Source and terms |
| --- | --- | --- |
| `openldac-sbc.dll` | Google libSBC with the OpenLDAC wrapper | [Apache 2.0 source and license](../vendor/sbc) |
| `openldac-aptx.dll` | libfreeaptx | [LGPL 2.1-or-later source and license](../vendor/aptx) |

The Windows-native diagnostic profile builds without either encoder DLL. The native preview is an experimental test-signed driver release. The plan’s requirement for an entirely project-owned codec path is still open for SBC. Production distribution and trademark review remain open.
