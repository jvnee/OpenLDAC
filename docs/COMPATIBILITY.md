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
from packet timing. An override test played steadily at bitpool 51 (about
345 kbps). This confirms that combination, not every Soundcore model.

SBC XQ and values above a receiver's advertised bitpool remain experimental.
Accepted configuration and packet counters alone do not establish audible playback.

Sony WH-1000XM5 USB SBC playback was also tested at 48 kHz: joint stereo at
bitpool 27 (about 201 kbps), and dual channel at bitpool 27 (about 360 kbps).
The dual-channel stream was reported steady. This validates dual-channel SBC at
that setting, not the higher-rate XQ preset. Keep the receiver's advertised limit
unless you are deliberately testing an override.

## Report a test

Include your Windows build, headset model, Bluetooth chip/USB ID, sample rate,
and whether install, sound, volume, reconnect and removal worked. Remove personal
details and Bluetooth addresses from logs before posting them. A successful test
can extend the tested-hardware table without guessing about an entire brand.
