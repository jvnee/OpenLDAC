# Build status

22 November 2026 · Windows 11 build 26200 · Target Sony WH-1000XM5

| Experiment | Result |
| --- | --- |
| E1 Windows BR/EDR L2CAP | Winsock opened the socket but returned `WSA 10050` on local bind. The RFCOMM control opened and bound outside the command sandbox. No remote connection was attempted. |
| E2 USB HCI | WinUSB probe identifies Barrot and supports the documented extended-feature padding quirk. The UGREEN `33FA:0010` is currently owned by the Windows Bluetooth stack. Physical WinUSB HCI exchange remains unverified. |
| E3 Android golden trace | Awaiting a capture from an LDAC-capable Android phone and the headset. |
| E4 WASAPI loopback | Real audio captured at 48 kHz stereo. Endpoint volume and mute comparison remains open. |

## Current implementation

- UGREEN Barrot `33FA:0010` is the first hardware target. USB descriptor IDs enable the compatibility path for `0010` and sibling `0012`. The probe reads version, basic and optional extended features, and the Classic ACL buffer size. BlueCaster issue #518 reports a successful information probe on `0012`. Linux documented the extra extended-feature reply byte on `0012`. The workaround on `0010` is covered with synthetic data and still needs a cold-start hardware run. [BlueCaster issue #518](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/518) · [Linux btusb fix](https://github.com/torvalds/linux/commit/7722d6fb54e4)
- An offline integration test brings up separate L2CAP signalling and media channels, selects an advertised LDAC stereo rate, and exercises AVDTP Configure, Open, Start, Suspend and Close. The A2DP packetizer writes whole frames into RTP with an LDAC payload header and observes the peer media MTU. The test uses a simulated sink and synthetic media bytes. The remaining live path needs ACL I/O and controller flow control, BR/EDR pairing and link management, and an encoder. [RFC 3550](https://www.rfc-editor.org/rfc/rfc3550#section-5.1) · [AOSP LDAC payload header](https://android.googlesource.com/platform/packages/modules/Bluetooth/+/cdb1c6dca4/system/stack/include/a2dp_vendor_ldac_constants.h)

## Code verification

- Windows x64, Rust 1.100.0 GNU toolchain. `cargo fmt --all -- --check`, `cargo build --locked --offline --workspace --all-targets`, `cargo clippy --locked --offline --workspace --all-targets -- -D warnings`, and `cargo test --locked --offline --workspace --all-targets` passed.
- Tests cover HCI commands, Barrot framing, ACL reassembly, L2CAP acceptance and MTUs, and AVDTP negotiation and error recovery.
- The built WinUSB example returned errors for a missing argument, a non-USB path and a nonexistent USB path. The Windows CI workflow is configured and has yet to run on GitHub.

## E1 — Windows Bluetooth sockets

Ran `./tools/probe-winsock.ps1` in PowerShell 7.6.9 outside the command sandbox:

```text
Windows build 26200, PowerShell 7.6.9
RFCOMM socket=ok bind=ok
L2CAP socket=ok bind=WSA 10050
```

The sandboxed repeat gave RFCOMM `WSA 10013` and L2CAP `WSA 10050`. The successful unsandboxed control rules out a general inability to bind Bluetooth sockets in the second run. The probe uses a local wildcard bind, so this is evidence about the tested Winsock entry point on this host. `10050` is `WSAENETDOWN`. [Microsoft Winsock error codes](https://learn.microsoft.com/en-us/windows/win32/winsock/windows-sockets-error-codes-2)

## E2 — UGREEN Barrot WinUSB controller

Read-only evidence from `pnputil /enum-devices /connected /class Bluetooth /deviceids`:

```text
Device Description: BARROT Bluetooth 5.4 Adapter
Status: Started
Driver Name: oem20.inf
Hardware IDs: USB\VID_33FA&PID_0010&REV_8891
Compatible IDs: USB\Class_E0&SubClass_01&Prot_01
```

The radio properties supplied by the owner report manufacturer `2279` (`0x08E7`, Barrot), HCI version/revision `13.516`, LMP version/subversion `13.6` and Barrot Windows driver `17.55.6.566`. These are Windows-side readings. Compare them with the HCI response after a true cold start over WinUSB. [Bluetooth SIG assigned numbers](https://www.bluetooth.com/specifications/assigned-numbers/)

1. Identify the adapter with `pnputil /enum-devices /connected /deviceid 'USB\VID_33FA&PID_0010' /deviceids /services /interfaces`. If any mouse or keyboard depends on this radio, use a wired or independent input device during the test.
2. Record the current driver binding. Temporarily bind the identified adapter to WinUSB once the temporary Windows Bluetooth interruption is approved. Check its service and WinUSB interface path with `pnputil /enum-devicetree '<device instance ID>' /services /interfaces`.
3. Power-cycle the USB adapter and pass the exact enabled interface path to the example. It resets the controller and reports its USB identity, HCI version, features and Classic ACL buffer limits. Save the output, then restore the original driver binding for regular Windows Bluetooth.

```powershell
New-Item -ItemType Directory -Force captures | Out-Null
cargo run --locked -p bt-hci --example probe-winusb -- '<WinUSB interface path>' 2>&1 |
    Tee-Object captures/e2-winusb.txt
```

The probe expects the standard Bluetooth HCI class on the default interface and uses the legacy control/interrupt transport. It does not load vendor firmware. Record any vendor initialization used and repeat from a cold USB replug. [Microsoft PnPUtil commands](https://learn.microsoft.com/en-us/windows-hardware/drivers/devtest/pnputil-command-syntax) · [Bluetooth SIG HCI commands and events](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core_v7.0/out/en/host-controller-interface/host-controller-interface--hci--functional-specification.html)

## E3 — Android golden trace

1. On an LDAC-capable Android phone, enable **Bluetooth HCI snoop log** in Developer options and restart Bluetooth. Connect the XM5 with **Prioritize Sound Quality** enabled and confirm the phone selected LDAC during playback. Use a short synthetic sound for the capture. Record the phone model, Android build, headset firmware and multipoint state.
2. Capture one fresh connection through playback start, a few seconds of audio and disconnect. Use `adb bugreport captures/xm5-bugreport.zip` and locate the Bluetooth snoop file in the report. If the report contains only the compressed in-memory extract, follow AOSP's `btsnooz.py` instructions and verify it includes both signaling and media. Disable snoop logging when finished. Keep raw captures in the ignored `captures/` folder.
3. Open the trace in Wireshark. Use `btavdtp` for the signaling sequence and `btl2cap` for channel setup. Record frame numbers, sender and acceptance of Set Configuration, LDAC bytes, Start initiator, the media-channel MTU by direction, media payload lengths and inter-packet timing. Verify there are media packets after the accepted Start. [AOSP HCI snoop instructions](https://source.android.com/docs/core/connect/bluetooth/verifying_debugging) · [Wireshark AVDTP fields](https://www.wireshark.org/docs/dfref/b/btavdtp.html) · [Wireshark L2CAP fields](https://www.wireshark.org/docs/dfref/b/btl2cap.html)

## E4 — WASAPI loopback and endpoint controls

`./tools/measure-loopback.ps1 -TestTone -Seconds 2` produced the following measurement on the Realtek speakers. The probe computed levels in memory and wrote no PCM file.

```text
rate=48000 channels=2 frames=95520 peak=0.035347 rms=0.024993 discontinuities=1
```

The one-second idle control returned zero frames. The tone result establishes capture, with one reported discontinuity. Sustained playback and discontinuity behavior have yet to be characterized.

To measure endpoint controls, stop other playback and keep the default output endpoint fixed. Run the tone command once at each of two unmuted Windows master volume levels, then once muted. Record volume, mute state, endpoint ID, frames and RMS, and restore the original setting. Compare results only for the same endpoint and mix format with a consistent baseline. Keep the test tone session volume fixed. Endpoint behavior can differ by device, so results apply to the tested endpoint.
