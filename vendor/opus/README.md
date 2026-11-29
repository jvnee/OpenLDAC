# Opus encoder

`openldac.c` is OpenLDAC's wrapper around Xiph.Org libopus 1.6.1. It encodes one
48 kHz stereo, 20 ms frame at 256 kbps CBR. The Android and PipeWire Bluetooth
formats share the encoder but negotiate separate vendor codec IDs.

`tools/build-opus.ps1` downloads the official source archive and checks SHA-256
`6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1`, published at
[Opus downloads](https://opus-codec.org/downloads/), before extraction. It builds
the generic floating-point implementation without optional DNN features. The
source archive stays in the ignored build cache, outside public Git history.

libopus uses the BSD license in [COPYING](COPYING), which accompanies the built
DLL as `LICENSE-opus.txt`. The OpenLDAC wrapper uses the project MIT license.
The upstream patent-license references remain in COPYING.

Build the optional USB app with `app/build.ps1 -IncludeOpus`. This does not add
Opus to the native Windows service. No Opus-capable Bluetooth sink has been
physically tested yet; encoder round-trip and protocol checks are automated.
