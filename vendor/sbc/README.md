# SBC encoder

`sbc.c`, `sbc.h`, `bits.c` and `bits.h` come from [Google's libsbc](https://github.com/google/libsbc), commit `6e505650145c9973d08a0bdd5e5f5e1914305e40`. They use the Apache 2.0 license in this directory. `openldac.c` is OpenLDAC's Windows DLL interface. It keeps the encoder context and frame layout on the C side.

OpenLDAC modified `sbc.c`'s bitpool validation to allow frames larger than their
input PCM byte count, while retaining SBC's mode/subband limits and caller-sized
output buffers. The override can reach 250 in stereo/joint stereo with eight
subbands, or 128 in dual channel. Those upper values are not a guarantee that a
Bluetooth receiver can play them; the connection MTU can limit the range further.
`tools/check-sbc-settings.c` round-trips all block/subband/allocation combinations
at low, middle and maximum bitpools, and checks undersized output buffers.
