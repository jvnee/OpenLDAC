# SBC encoder

`sbc.c`, `sbc.h`, `bits.c` and `bits.h` come from [Google's libsbc](https://github.com/google/libsbc), commit `6e505650145c9973d08a0bdd5e5f5e1914305e40`. They use the Apache 2.0 license in this directory. `openldac.c` is OpenLDAC's Windows DLL interface. It keeps the encoder context and frame layout on the C side.

OpenLDAC modified `sbc.c`'s bitpool validation to allow frames larger than their
input PCM byte count, while retaining SBC's mode/subband limits and caller-sized
output buffers. The override can reach 250 in stereo/joint stereo with eight
subbands, or 128 in dual channel. Those upper values are not a guarantee that a
Bluetooth receiver can play them; the connection MTU can limit the range further.
`tools/check-sbc-settings.c` round-trips all block/subband/allocation combinations
at low, middle and maximum bitpools, and checks undersized output buffers.

The encoder's dual-channel path also contained a redundant scale-factor pass.
The shared scale-factor routine already handles both channels; starting a second
pass at channel two accessed beyond the two-channel arrays. OpenLDAC removes that
pass. This memory-safety correction alone does not establish receiver compatibility.

`tools/check-sbc-fidelity.ps1 -Dll <absolute-DLL-path> -Ffmpeg <ffmpeg.exe>`
generates quiet synthetic stereo fixtures and decodes them with an independent
FFmpeg build. It checks exact sample counts, tone level, residual noise and
channel isolation for dual channel, stereo and joint stereo. It does not play
sound or access a Bluetooth adapter.
