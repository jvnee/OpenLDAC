# LDAC bitstream notebook

## Confirmed from public source

LDAC uses A2DP's vendor-specific codec type `0xFF` with vendor ID `0x0000012D` and codec ID `0x00AA`. Android defines sampling-rate and channel-mode masks in its A2DP LDAC header. These describe stream negotiation and packetization. The matching XM5 Set Configuration bytes still need confirmation against a capture. [AOSP LDAC constants](https://android.googlesource.com/platform/packages/modules/Bluetooth/+/cdb1c6dca4/system/stack/include/a2dp_vendor_ldac_constants.h) · [Bluetooth SIG A2DP](https://www.bluetooth.com/specifications/specs/advanced-audio-distribution-profile-1-4-1/)

## Fixture and decoder work pending

Frame headers, frame lengths, channel configuration, scale factors, band layout and coded spectral data are unverified. When generating fixtures, record the reference encoder revision, PCM format, sample rate, quality setting and hashes of both PCM and LDAC data. Use synthetic tones, sweeps, impulses and noise first. Keep vendor A2DP fields and codec frame fields in separate fixture metadata so transport and decoder tests can run independently.

The first codec milestone is a decoder checked against an independent decoder on known fixtures. Encoder comparison follows after that baseline. [AOSP reference encoder](https://android.googlesource.com/platform/external/libldac/+/refs/heads/main/)
