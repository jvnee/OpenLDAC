# Headphones and Bluetooth adapters

Compatibility depends on the headphones, controller, Windows driver and playback mode. A motherboard name alone does not identify its Bluetooth chip; board revisions can use different modules.

This page includes the next desktop build. The published preview 4 native
installer remains LDAC-only, and its USB package has the earlier controller list.

## Native playback

Native playback uses the radio's existing Windows Bluetooth driver. There is no USB-chip allowlist for this path. Setup binds the selected Classic Bluetooth Audio Sink profile and leaves the radio on its Windows driver.

The local build offers LDAC, SBC, SBC XQ, AAC, aptX, aptX HD and LHDC V5. The headphones must advertise the selected codec. Windows support for an adapter does not prove that this preview works with every profile-driver combination.

| Hardware or feature | Evidence |
| --- | --- |
| Sony WH-1000XM5 + UGREEN Barrot `33FA:0010` | LDAC listening, volume/mute, gestures, battery, Sony noise controls, service restart, adapter recovery and sleep/wake tested on one PC. |
| XM5 SBC and SBC XQ | Listening tested; SBC 53 has had intermittent jitters during earlier runs. Keep the safe preset if playback breaks up. |
| XM5 AAC | Packet-limited playback around 154 kbps passed a listening check. Higher targets are not hardware-verified. |
| aptX, aptX HD and LHDC V5 | Offline encoder/transport checks. A compatible physical receiver still needs testing. |
| Other headphones and Windows-supported Intel, Realtek, MediaTek, Qualcomm or Broadcom radios | Generic device selection and negotiation. Physical tests are needed for each combination. |
| LE Audio-only devices and simultaneous native headsets | Not supported by this Classic A2DP preview. |

Native playback uses test-signed drivers. This preview is not Microsoft production-signed; follow the [native setup guide](SETUP.md).

## USB playback

USB playback takes over one Bluetooth adapter and restores its Windows driver when stopped. It does not require our native driver or Windows Test Mode. Other devices using that adapter disconnect during takeover.

The next app, protected playback worker and Rust engine share one controller catalog. Its 22 USB identities cover the following cohorts:

| Controller cohort | USB IDs | Current qualification |
| --- | --- | --- |
| Barrot | `33FA:0010`, `33FA:0012` | UGREEN `0010` has physical playback evidence. `0012` uses the same scoped framing policy but needs its own listening test. |
| CSR | `0A12:0001` | Experimental. The ID is also used by clones; controller checks can reject them. |
| Intel legacy-version cohort | `8087:0025`, `0026`, `0029` | Experimental retained-firmware handoff. Vendor firmware status must be operational before and after Reset. |
| Intel TLV-version cohort | `8087:0032`, `0033` | Experimental retained-firmware handoff with TLV identity/image-state checks before and after Reset. |
| Realtek RTL8821C/CE | `0BDA:C821`; `13D3:3529`, `3533`, `3558` | Experimental. Rejects known ROM and invalid versions before and after Reset. |
| Realtek RTL8761BU/BUV | `0BDA:8771`, `0B05:190E`, `2357:0604` | Experimental retained-patch candidate checks; physical acceptance pending. |
| Realtek RTL8852AE | `0BDA:2852`, `C852` | Experimental retained-patch candidate checks; physical acceptance pending. |
| Realtek RTL8852BE | `0BDA:4853`, `B85B`, `887B` | Experimental retained-patch candidate checks; physical acceptance pending. |
| Realtek RTL8852CE | `13D3:3586`, `3587` | Experimental retained-patch candidate checks; physical acceptance pending. |

The catalog enables qualification attempts. It is not a list of 22 tested adapters. If Windows firmware does not survive takeover, the engine refuses playback and the worker attempts to restore Windows Bluetooth. This build does not upload controller firmware.

Takeover requires the Windows Bluetooth setup class, an original driver that can be restored, and a primary `E0/01/01` HCI interface with valid interrupt-IN, bulk-IN and bulk-OUT endpoints. Wi-Fi functions, RFCOMM software devices and arbitrary composite interfaces are not eligible.

The Realtek `13D3:3558` reported for a B550M DS3H AC R2 belongs to the RTL8821CE cohort. That identifies its policy, not a completed test of that board. Check the actual radio hardware ID on each PC.

Controller IDs and protocol layouts were checked against the upstream [USB controller table](https://github.com/torvalds/linux/blob/master/drivers/bluetooth/btusb.c), [Realtek family definitions](https://github.com/torvalds/linux/blob/master/drivers/bluetooth/btrtl.c), [Intel version definitions](https://github.com/torvalds/linux/blob/master/drivers/bluetooth/btintel.h) and [Microsoft USB class guidance](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/supported-usb-classes). Upstream inclusion does not establish Windows takeover compatibility.

## Testing with friends

Start with the safe SBC preset or a previously tested LDAC setting. Test playback, Windows volume/mute, stop/restore, adapter reconnect and sleep/wake before raising quality or enabling an override. Accepted configuration and packet counters do not prove audible playback.

Use the app's compatibility report. It includes detected Bluetooth VID/PID pairs even when a controller is not enabled for USB; it excludes serial numbers and Bluetooth addresses. Add the headphone model and what you heard, then review the text before sharing.

See [USB setup](USB_SETUP.md) for the first connection and [codec status](../README.md#codecs) for encoder limitations.
