# Headphones and adapters

## Native Windows preview

The installer lists paired Bluetooth Audio Sink devices and lets you choose one.
It binds OpenLDAC to that audio child only. It does not install a USB driver or
select a different radio behind your back. The adapter name comes from the
selected device's Windows parent chain.

The Bluetooth protocol code has no Sony address, product ID, or vendor-specific
pairing requirement. It discovers the headset's stream endpoints and codec
capabilities through AVDTP. It opens media only after the headset advertises LDAC
stereo at the selected Windows sample rate and accepts configuration.

The packaged profile has a generic A2DP Audio Sink match. The XM5-specific match
remains for existing installations. Setup uses the selected device instance,
which prevents installing on every paired headset with the same generic ID.

| Device or adapter | Status |
| --- | --- |
| Sony WH-1000XM5 + UGREEN Barrot `33FA:0010` | Native music, 48 kHz/990 preset, Windows volume/mute, power-cycle reconnect and playback after a Windows restart confirmed on one PC. |
| Other LDAC headphones or speakers | Generic discovery and driver binding implemented. No physical listening test on other models yet. |
| Intel, Realtek, MediaTek, Qualcomm, Broadcom or other Windows-supported laptop/USB radios | Native path uses Windows Bluetooth transport. Eligible through the selected headset; hardware testing is still needed. |
| Headphones without LDAC | No native LDAC playback. Keep or restore the original Windows audio driver. |
| LE Audio-only devices | Not supported by this Classic A2DP preview. |
| Multiple simultaneous native headsets | Not supported. The service currently opens exactly one bound native profile. |

An adapter brand alone is not enough to guarantee compatibility. It needs a
working Windows Classic Bluetooth driver, and its driver must expose the
profile-driver interfaces OpenLDAC uses. The installer shows the associated radio
instead of presenting an untested list of supposedly supported chips.

Brand names do not establish codec support. Check the exact headphone model's
specification for LDAC, including any multipoint or app setting that disables it.
For a headset that supports only AAC, SBC or aptX, leave its Windows driver in
place. The native preview does not add those encoders.

## Older USB fallback

The older app has independent controller initialization and an adapter handoff.
Its code includes Barrot `33FA:0010` and `33FA:0012`, experimental CSR
`0A12:0001`, and Intel `8087:0026`, `8087:0029`, `8087:0032`, `8087:0033` paths.
These IDs are not the native preview's compatibility list. Intel firmware must
remain operational across that handoff. See [USB fallback](USB_FALLBACK.md).

Soundcore Mini 3 SBC playback at 48 kHz joint stereo was tested with the UGREEN
Barrot adapter. A 60-second listening test passed after separating capture polling
from packet timing. The speaker advertised bitpool 27. An override test played
steadily at bitpool 51 (about 345 kbps); bitpool 63 (about 417 kbps) was silent.
Transmitting valid packets above the advertised maximum does not establish that
the receiver decodes them. This confirms that combination, not every Soundcore model.

The same Mini 3 did not pass dual-channel SBC/XQ listening tests: bitpool 38 was
silent, and a fresh stream at the advertised bitpool 27 produced distorted,
intermittent audio. A further 20-second test at bitpool 13 with the corrected
encoder also produced whining, despite zero missing PCM frames or clock resets.
Use ordinary SBC joint stereo for this tested combination.
The cause is under investigation; accepted configuration and packet counters are
not a successful listening test. Bitpool 61 in joint stereo was separately
reported working by the user, but was not measured in the scripted test.

## Report a test

Include your Windows build, headset model, Bluetooth chip/USB ID, sample rate,
and whether install, sound, volume, reconnect and removal worked. Remove personal
details and Bluetooth addresses from logs before posting them. A successful test
can extend the tested-hardware table without guessing about an entire brand.
