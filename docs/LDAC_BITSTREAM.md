# LDAC bitstream notebook

## Confirmed from public source

LDAC uses A2DP's vendor-specific codec type `0xFF` with vendor ID `0x0000012D` and codec ID `0x00AA`. Android defines sampling-rate and channel-mode masks in its A2DP LDAC header. These describe stream negotiation and packetization. The matching XM5 Set Configuration bytes still need confirmation against a capture. [AOSP LDAC constants](https://android.googlesource.com/platform/packages/modules/Bluetooth/+/cdb1c6dca4/system/stack/include/a2dp_vendor_ldac_constants.h) · [Bluetooth SIG A2DP](https://www.bluetooth.com/specifications/specs/advanced-audio-distribution-profile-1-4-1/)

## Fixture and decoder work pending

`ldac-core` reads and writes the three-byte LDAC frame header. After the `0xAA` sync byte, the next 16 bits hold a three-bit rate index, a two-bit channel configuration, a nine-bit payload length minus one, and a two-bit frame status, most significant bit first. The four supported rate indexes map to 44.1, 48, 88.2 and 96 kHz in order. The first two represent 128 samples per channel, and the latter two represent 256. The tests use constructed headers and payload lengths, with interoperability to be tested on reference-encoded frames. [AOSP reference header writer](https://android.googlesource.com/platform/external/libldac/+/refs/heads/main/src/pack_ldac.c) · [AOSP sample-rate mapping](https://android.googlesource.com/platform/external/libldac/+/refs/heads/main/src/tables_ldac.c)

The analysis transform takes one PCM hop per channel, applies a sine-squared window across two hops and computes frequency-ordered MDCT coefficients with a `2/N` scale, where `N` is the hop size. Impulse tests cover bin order and overlap at all four rates. A second test checks selected bins against an independent evaluation of the AOSP butterfly and tables in `f64` for both hop sizes. An offline comparison with the compiled AOSP floating-point implementation checked four synthetic inputs per hop size and found a maximum absolute MDCT difference of `4.77e-8` in normalized PCM units. The direct implementation precomputes weights for comparison with future implementations. [AOSP window tables](https://android.googlesource.com/platform/external/libldac/+/eeee1a3f5f8df1282e3a6d297085885fd886737b/src/tables_sigproc_ldac.c) · [AOSP MDCT](https://android.googlesource.com/platform/external/libldac/+/eeee1a3f5f8df1282e3a6d297085885fd886737b/src/mdct_ldac.c)

Spectral normalization groups 128 bins into 26 quantization units and 256 bins into 34. It normalizes each group independently and produces a five-bit scale factor index. All 240 scale factor indices matched the compiled AOSP reference for those eight inputs. Given the same spectral bins, the normalized output also matched exactly. [AOSP quantization units](https://android.googlesource.com/platform/external/libldac/+/eeee1a3f5f8df1282e3a6d297085885fd886737b/src/tables_ldac.c) · [AOSP normalization](https://android.googlesource.com/platform/external/libldac/+/eeee1a3f5f8df1282e3a6d297085885fd886737b/src/quant_ldac.c)

The Rust encoder emits stereo LDAC at 44.1, 48, 88.2 or 96 kHz with 110, 220 or 330 bytes per frame. It uses one scale per corresponding pair of left and right quantization units and allocates spare bits to lower-frequency units. At 48 kHz, two channels of seeded broadband noise at one-third full scale measured 31.63 dB SNR at 660 kbps and 51.86 dB at 990 kbps. The decoded signal had a one-hop delay. The XM5 played Windows music at both bitrates at 48 kHz in separate 30-second USB tests. The USB desktop playback path is still fixed at 48 kHz. [Independent decoder revision](https://github.com/hegdi/libldacdec/tree/7f3bd6cc1586b764b02f2e4f20b16c7ff18758b9)

One-second stereo fixtures from `cargo run --release -p ldac-core --example ldac-lab -- output.ldac 96000 990` use 440 Hz on the left and 997 Hz on the right. The independent decoder accepted every frame at all 12 rate and size combinations. The table shows SNR over the aligned tone interval, omitting the start and tail. This test measures synthetic tones, so it does not establish music quality or useful bandwidth at the higher rates.

| Sample rate | 110 bytes per frame | 220 bytes per frame | 330 bytes per frame |
| --- | ---: | ---: | ---: |
| 44.1 kHz | 51.19 dB | 70.11 dB | 70.11 dB |
| 48 kHz | 51.56 dB | 70.04 dB | 70.04 dB |
| 88.2 kHz | 51.12 dB | 70.07 dB | 70.07 dB |
| 96 kHz | 51.58 dB | 70.07 dB | 70.07 dB |

## Reference playback clips

Build the local fixture generator with Zig's C compiler and a separate AOSP checkout. The fixture generator and libldac are independent of the OpenLDAC executable. The tone runs for about two seconds, alternates between 440 and 660 Hz, and peaks below −28 dBFS. The output is raw 48 kHz stereo LDAC.

```powershell
git clone https://android.googlesource.com/platform/external/libldac captures/ldac-reference
git -C captures/ldac-reference checkout eeee1a3f5f8df1282e3a6d297085885fd886737b
zig cc -target x86_64-windows-gnu -O2 -I captures/ldac-reference/inc tools/reference-ldac-tone.c captures/ldac-reference/src/ldaclib.c captures/ldac-reference/src/ldacBT.c -o captures/ldac-fixture.exe
& .\captures\ldac-fixture.exe captures/xm5-660.ldac 660
& .\captures\ldac-fixture.exe captures/xm5-990.ldac 990
```

On an isolated WinUSB-bound adapter, pass the clip to the probe with `--avdtp <address> --clip captures/xm5-660.ldac` after OpenLDAC has paired with the headset. A fresh pairing can use `--pair <address> --clip captures/xm5-660.ldac`.
