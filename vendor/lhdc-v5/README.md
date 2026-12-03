Experimental LHDC V5 lossy encoder

Source: https://github.com/WillyBilly06/LHDC-V5-Encoder
Revision: 3f9d1980fa9c57cdfb78792f9455a7dbac50edda
Source archive SHA256: fcca8d9b6377e41172b164dcfa95859205121efc0b3400936a9abb8377a8388d

This portable C port is Apache-2.0, with a KISS FFT component under BSD-3-Clause.
The upstream implementation is unmodified. serein_lhdc.c is the separate
Apache-2.0 adapter. It supports 48 kHz stereo, 16/24-bit input, version 1,
5 ms lossy frames at 400 kbps. Optional features and automatic selection are
disabled. Encoding and offline transport tests do not establish compatibility
with a physical receiver. LHDC is Savitech's codec; this integration makes no
certification or endorsement claim.

Build with tools/build-lhdc-v5.ps1. Keep the license, notice, upstream source
archive, and adapter source beside the DLL when distributing the optional bundle.
