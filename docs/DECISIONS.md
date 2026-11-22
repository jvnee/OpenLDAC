# Decisions

## UGREEN Barrot controller for the first Bluetooth milestone

Develop a user-mode Bluetooth Classic stack over WinUSB. Target the owner's UGREEN Barrot `33FA:0010` first. It is the only detected Windows Bluetooth radio and currently uses `BTHUSB`. A live probe requires WinUSB to own that controller temporarily, which interrupts Windows Bluetooth on this machine until the original binding is restored.

Winsock is useful as a feasibility check. Its documented Bluetooth protocol is RFCOMM. On this PC the experimental L2CAP socket opened but could not bind. A kernel profile driver remains a later option. [Microsoft Bluetooth Winsock](https://learn.microsoft.com/en-us/windows/win32/bluetooth/bluetooth-and-socket) · [Local experiment](STATUS.md#e1--windows-bluetooth-sockets)

## Separate protocol logic from I/O

`bt-hci` builds controller commands and fragments and reassembles Classic ACL frames. `bt-l2cap` handles Basic Mode channel setup and MTUs. `bt-avdtp` handles source-side stream negotiation, with an integration test exercising all three layers. The platform-specific WinUSB example uses Microsoft `windows-sys` API bindings as a development dependency. The Winsock and WASAPI probes use PowerShell and C# to measure Windows behavior before designing production interfaces.

## Keep the implementation original

Use Bluetooth SIG and Microsoft documentation for contracts. Consult BlueCaster as a transport and hardware precedent. Use AOSP LDAC and an independent decoder to generate and validate lab fixtures. Keep oracle implementations outside the shipped product. Decide any temporary encoder integration separately before adopting it.
