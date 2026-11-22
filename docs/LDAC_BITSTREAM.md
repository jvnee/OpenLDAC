# LDAC bitstream notebook

## Confirmed from public source

LDAC uses A2DP's vendor-specific codec type `0xFF` with vendor ID `0x0000012D` and codec ID `0x00AA`. Android defines sampling-rate and channel-mode masks in its A2DP LDAC header. These describe stream negotiation and packetization. The matching XM5 Set Configuration bytes still need confirmation against a capture. [AOSP LDAC constants](https://android.googlesource.com/platform/packages/modules/Bluetooth/+/cdb1c6dca4/system/stack/include/a2dp_vendor_ldac_constants.h) · [Bluetooth SIG A2DP](https://www.bluetooth.com/specifications/specs/advanced-audio-distribution-profile-1-4-1/)

## Fixture and decoder work pending

`ldac-core` reads and writes the three-byte LDAC frame header. After the `0xAA` sync byte, the next 16 bits hold a three-bit rate index, a two-bit channel configuration, a nine-bit payload length minus one, and a two-bit frame status, most significant bit first. The four supported rate indexes map to 44.1, 48, 88.2 and 96 kHz in order. The first two represent 128 samples per channel, and the latter two represent 256. The tests use constructed headers and payload lengths, with interoperability to be tested on reference-encoded frames. [AOSP reference header writer](https://android.googlesource.com/platform/external/libldac/+/refs/heads/main/src/pack_ldac.c) · [AOSP sample-rate mapping](https://android.googlesource.com/platform/external/libldac/+/refs/heads/main/src/tables_ldac.c)

The analysis transform takes one PCM hop per channel, applies a sine-squared window across two hops and computes frequency-ordered MDCT coefficients with a `2/N` scale, where `N` is the hop size. Impulse tests cover bin order and overlap at all four rates. A second test checks selected bins against an independent evaluation of the AOSP butterfly and tables in `f64` for both hop sizes. The direct implementation precomputes weights for comparison with future implementations. Comparison with a compiled reference encoder and real-time throughput remain to be measured. [AOSP window tables](https://android.googlesource.com/platform/external/libldac/+/eeee1a3f5f8df1282e3a6d297085885fd886737b/src/tables_sigproc_ldac.c) · [AOSP MDCT](https://android.googlesource.com/platform/external/libldac/+/eeee1a3f5f8df1282e3a6d297085885fd886737b/src/mdct_ldac.c)

Scale factors, band layout and coded spectral data are unverified. When generating fixtures, record the reference encoder revision, PCM format, sample rate, quality setting and hashes of both PCM and LDAC data. Use synthetic tones, sweeps, impulses and noise first. Keep vendor A2DP fields and codec frame fields in separate fixture metadata so transport and decoder tests can run independently.

The first codec milestone is a decoder checked against an independent decoder on known fixtures. Encoder comparison follows after that baseline. [AOSP reference encoder](https://android.googlesource.com/platform/external/libldac/+/refs/heads/main/)
