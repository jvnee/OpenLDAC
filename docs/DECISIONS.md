# Decisions

## UGREEN Barrot controller for the first Bluetooth milestone

Develop a user-mode Bluetooth Classic stack over WinUSB. Target the owner's UGREEN Barrot `33FA:0010` first. It is the only detected Windows Bluetooth radio and currently uses `BTHUSB`. A live probe requires WinUSB to own that controller temporarily, which interrupts Windows Bluetooth on this machine until the original binding is restored.

Winsock is useful as a feasibility check. Its documented Bluetooth protocol is RFCOMM. On this PC the experimental L2CAP socket opened but could not bind. A kernel profile driver remains a later option. [Microsoft Bluetooth Winsock](https://learn.microsoft.com/en-us/windows/win32/bluetooth/bluetooth-and-socket) · [Local experiment](STATUS.md#e1--windows-bluetooth-sockets)

## Separate protocol logic from I/O

`bt-hci` builds controller commands and fragments and reassembles Classic ACL frames. `bt-l2cap` handles Basic Mode channel setup and MTUs. `bt-avdtp` handles source-side stream negotiation, with an integration test exercising all three layers. The platform-specific WinUSB example uses Microsoft `windows-sys` API bindings as a development dependency. The Winsock and WASAPI probes use PowerShell and C# to measure Windows behavior before designing production interfaces.

## Keep the implementation original

Use Bluetooth SIG and Microsoft documentation for contracts. Use AOSP LDAC and an independent decoder to generate and validate lab fixtures. Keep oracle implementations outside the shipped product. Decide any temporary encoder integration separately before adopting it.

## Windows-managed audio and USB takeover

The desktop app runs with the caller's permissions. Playback setup puts the driver tools and engine under Program Files. The elevated session can switch a supported USB adapter for the duration of playback and restore its original driver afterward. Setup itself leaves the adapter on its current driver.

Windows Bluetooth and OpenLDAC's WinUSB transport need exclusive access to the same adapter. The optional connection prompt shows when Windows connects. Starting a WinUSB session still needs consent to switch drivers and a valid OpenLDAC pairing. A native integration needs a Windows Bluetooth profile driver and audio endpoint that can use the Windows-managed radio and bonds. Before implementing a release driver, prove that the profile can take over the headset's A2DP session and expose a normal Windows playback endpoint. Distribution will require Windows driver signing. [Microsoft Bluetooth profile drivers](https://learn.microsoft.com/en-us/windows-hardware/drivers/bluetooth/bluetooth-profile-drivers-overview) · [Microsoft driver signing](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/driver-signing)

The native profile probe in `driver/windows` uses the remote device that Windows supplies to the Bluetooth profile. It opens an authenticated L2CAP channel on the Windows stack and implements an administrator-only AVDTP Discover request. It is separate from the desktop bundle. Build it with `build-probe.ps1` using Zig and the SDK and WDK package directories containing `Include`. This produces an unsigned driver binary. Native playback still needs a signed profile binding, a Windows audio endpoint, and a connection and playback lifecycle verified on hardware.
