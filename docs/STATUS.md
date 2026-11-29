# Build status

## Windows-native profile feasibility

November 28 native diagnostic testing, explicitly approved on the mini PC, identified the Windows Audio hang. Disassembly showed that the memory-fill implementation built from `__stosb` had become a jump to `memset` itself. The corrected helper uses volatile byte stores. After reboot and installation of the corrected Microsoft-linked package, the **Headphones (OpenLDAC Audio)** endpoint opened at 48 kHz and its allocation, mapping, playback and cleanup trace completed. After successful playback and power-cycle tests, both native kernel services are enabled for Plug and Play startup; the listener subsequently confirmed playback after reboot.

The XM5 profile probe has now played audible LDAC through the live Windows Bluetooth stack while the UGREEN radio uses BTHUSB. A four-second 48 kHz/990 kbps tone submitted 1,500 media packets, completed AVDTP Close and was confirmed audible by the listener. The native service is installed in a protected Program Files directory and has played the user's Windows audio from **Headphones (OpenLDAC Audio)** with the GUI closed. After capture pacing and two-frame media batching, the listener reported steady music. Windows volume and mute passed. Power-cycle reconnect initially failed. Closing both L2CAP channels in a passive work item as soon as the remote disconnect arrives restored automatic playback in the next hardware test. Both close BRBs succeeded. Playback after reboot was subsequently confirmed by the listener. See the [native playback report](NATIVE_PLAYBACK_REPORT.md).

The initial channel-open failure also occurred with the Microsoft audio profile. Removing the stale XM5 bond and pairing in Windows restored its normal connection. A subsequent native attempt opened an authenticated, encrypted L2CAP channel successfully, but the AVDTP Discover exchange timed out. Some later attempts returned `STATUS_REQUEST_NOT_ACCEPTED` with L2CAP response `0x0004` (no resources). Windows translates that status into error 71; its wording does not establish a controller connection-count limit.

The probe now publishes an A2DP Source SDP record with AVDTP 1.3 on PSM `0x0019` and removes the record during device power-down. `driver/windows/test-source-record.ps1` verifies its six attributes using the Windows Bluetooth SDP parser. Windows accepted the PSM registration, listener registration and source record on the mini PC. The XM5 then opened an incoming signalling channel, which the new listener accepted with `BRB_L2CA_OPEN_ENHANCED_CHANNEL_RESPONSE`. A control trace captured the headset's Discover command `[10, 01]`; the client had been ignoring it. The protocol now answers that command without consuming its own pending transaction, with regression coverage using the captured packet. A subsequent timeout correction allowed the tone test to finish, as described above. Bluetooth diagnostics require `build-probe.ps1 -TraceBluetooth`; normal builds do not emit a series of System error events on every connection attempt.

The immediate read-timeout cause was the BRB timeout representation. In the matching Windows build, BthPort forwards that value to `KeSetTimer`. Supplying `2000` therefore expires against an absolute timestamp near the epoch. The corrected bridge supplies a negative relative interval in 100 ns units. A native tone passed after that correction. `test_bluetooth_timeout.c` checks the conversion, including the five-millisecond poll and integer overflow boundary. This observed behavior differs from the milliseconds wording in the public BRB member documentation and must be checked on other Windows builds.

Native service optimization is in progress. A single-thread service initially inserted zero PCM whenever a Windows capture batch had not arrived. A 40 ms reserve removed that behavior, but one ten-second window still delivered only 450.9 kbps with 21 underruns. Multimedia scheduling and a scoped one-millisecond timer request improved a later window to 991.6 kbps with zero capture underruns, though the listener still heard cutouts and peak scheduling lateness reached 29 ms. The current test separates WASAPI capture and LDAC encoding from Bluetooth delivery using a bounded 48-hop queue. Capture COM objects remain on their owning thread. The service logs codec payload throughput, underruns, buffer clock resets, peak lateness and peak send time every ten seconds. After two-frame media batching and the final producer pacing fix, the listener reported steady playback.

The latest USB fallback test waited for the WH-1000XM5 at 990 kbps. The listener confirmed that music started on power-on and resumed after a headset power cycle within the same approved session. The controller accepted 990.0 kbps of codec payload over a ten-second window. Stopping the session restored the Barrot Windows driver. See the [bitrate report](BITRATE_REPORT.md).

On November 24, the USB background task started after a real Windows restart and sign-in, swapped the UGREEN adapter to WinUSB, and waited with the app closed. On normal XM5 power-on the listener heard Windows music. Diagnostics reported 48 kHz stereo LDAC, sending 990.3 kbps of codec payload over ten seconds. The first live run used a PowerShell task action with a visible console. A windowless launcher has since been added for new setups.

Read-only PnP inspection on Windows 11 build 26200 identified the Sony Audio Sink profile child as `BTHENUM\{0000110B-0000-1000-8000-00805F9B34FB}_VID&0002054C_PID&0DF0`. It uses the `MEDIA` setup class and Microsoft’s `microsoft_bluetooth_a2dp_src.inf` with service `BthA2dp`. The test INF matches this Sony Audio Sink child. The UGREEN radio and the headset’s other profile drivers stay on their existing bindings.

For experiment E5, build the x64 probe with `driver/windows/build-probe.ps1`. Sign and bind the diagnostic package to the XM5 Audio Sink child in a disposable Windows VM with Bluetooth USB passthrough and a snapshot. After pairing in Windows, run `read-probe.ps1` elevated on the VM. Record the Discover reply and both MTUs. Then switch the same child back to its Microsoft driver and confirm that the normal audio endpoint returns. The probe has no render endpoint of its own.

There was no accessible test VM. The owner subsequently approved these native diagnostic tests on the mini PC. The profile still builds separately from the desktop app.

The test profile now opens separate authenticated signalling and media channels for the Rust client through the [bridge ABI](DRIVER_IOCTL.md). Unit tests exercise the LDAC negotiation, MTU rejection and RTP timestamps with a simulated headset. For an isolated VM run after E5, build the Rust binaries with `cargo build --locked --release -p native-profile`. Run `profile-tone 2 660` against the bound test profile for a quiet two-second tone. A third argument chooses 44.1, 48, 88.2 or 96 kHz.

`profile-service --service-lab` is a Windows Service Control Manager entry point for the VM. When registered as `OpenLDACNativeLab`, it listens for arrival and removal of the bound profile. It retries after disconnection even if Windows keeps the profile present. It uses the default Windows stereo render mix as a temporary source at 44.1, 48, 88.2 or 96 kHz. It starts on audible input, suspends after three seconds of silence, and resumes on the next audio. The source output can still play locally. The product endpoint and installer must remain separate from this lab path. The owner later approved installation on the mini PC; the installed service uses the dedicated OpenLDAC endpoint rather than the default mix.

The service now also responds to headset-initiated AVDTP Start and Suspend on the existing signalling channel. Native test builds can include the driver and both Rust clients in one directory by passing `-Cargo <path-to-cargo.exe>` to `driver/windows/build-probe.ps1`.

The lab package also builds `OpenLdacRender.sys`, a separate WaveRT headphones output called OpenLDAC Audio. Its stereo PCM formats are 16- and 24-bit at 44.1, 48, 88.2 and 96 kHz. The lab boot service reads the mix for the selected endpoint ID and uses that sample rate for LDAC. If that endpoint is missing, it retries the same ID. It leaves other output devices alone. The owner-approved mini PC test created the endpoint and played native audio. Reboot playback remains to be accepted.

On the mini PC in Test Mode, Windows accepted the signed render package but returned Device Manager Code 39 with problem status `0xc0000018` when starting the LLD-linked driver. Changing the subsystem version and file alignment did not resolve it. With the same source linked using Microsoft's `link.exe` via `build-probe.ps1 -Linker`, Windows started the driver and created **Headphones (OpenLDAC Audio)**. The audio preflight then stalled while creating the Windows audio device enumerator, before it could open the endpoint. Live removal also stalled, so the render service was disabled for the next boot. After rebooting, the device, driver package, and both copies of its machine trust certificate were removed. The original XM5 profile and Barrot radio bindings were verified, and the Realtek output opened at 48 kHz. The test did not bind the OpenLDAC XM5 profile or register the boot service.

A second Microsoft-linked build supplied the Windows endpoint with an explicit 48 kHz stereo PCM format and a WaveRT DMA description. The endpoint appeared again, but the timed Windows Audio preflight still failed. Live removal stalled again. After rebooting with the test driver disabled, its device, package and certificate were removed and the Realtek output opened at 48 kHz. Both stock Bluetooth bindings remained in place. The failure still occurs before any OpenLDAC connection to the headset.

Run `driver/windows/build-signing-cab.ps1 -Inf2Cat <WDK Inf2Cat.exe> -BuildDirectory <native build directory> -OutputDirectory <destination>` to validate both x64 driver packages and create their catalogs and the unsigned signing cabinet. It includes both symbol files. The cabinet needs the project owner's signing credentials and a Microsoft Hardware Developer Program submission for normal Windows deployment. [Microsoft driver signing guide](https://learn.microsoft.com/windows-hardware/drivers/dashboard/code-signing-attestation)

For an isolated test installation, run `driver/windows/build-test-signed.ps1` with `-SignTool`, `-Inf2Cat`, `-BuildDirectory` and `-OutputArchive`. The ZIP contains an embedded signature on each driver, signed catalogs, the lab clients and the public test certificate. Each invocation uses a fresh certificate and discards its private key. The build does not install the certificate. The test system must be prepared to accept the test certificate and load test-signed drivers before installing either package. [Microsoft test-signing guide](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/test-signing)

In a disposable Windows 11 VM with a snapshot and Bluetooth USB passthrough, sign both lab packages, install the Bluetooth profile on the XM5 Audio Sink child, and install the render package on `ROOT\OPENLDACRENDER`. Use `Get-PnpDevice -PresentOnly -Class AudioEndpoint` to find OpenLDAC Audio and pass the part of its instance ID after `SWD\MMDEVAPI\` to `install-lab-service.ps1 -EndpointId`. The script checks that the endpoint opens and registers the service to boot automatically after Windows Audio. Select OpenLDAC Audio once in Windows Sound. Test a reboot with the headset off, then turn it on and play audio without starting the desktop app. Repeat with a headset power cycle and with a Windows mix format change. Take an LDAC trace and check that the controller is still on its original Windows driver. To remove the boot service, run `install-lab-service.ps1 -Remove`. To undo both lab driver installations, restore the VM snapshot.

| Addendum A milestone | Ready for testing or still open |
| --- | --- |
| B0 · Windows stack feasibility | The test-signed profile binds on the approved mini PC, negotiates LDAC and has played an audible tone using the Windows-owned radio. |
| B1 · Bluetooth bridge | The bridge and Rust client build and have simulated AVDTP coverage. Incoming signalling and headset Discover/capability replies passed native testing. Project-owned SBC remains open. |
| B2 · Windows render endpoint | The corrected standalone WaveRT endpoint opens at 48 kHz on the mini PC. End-to-end native music and Windows volume/mute passed. PnP grouping, direct PCM handoff and other formats remain open. |
| B3 · LDAC playback | An independent decoder accepts all 12 sample-rate and quality combinations. Native 48 kHz/990 tone and steady live music passed after buffering and two-frame batching; other native formats remain unverified. |
| B4 · Automatic operation | The test service can be registered for automatic boot with a dedicated endpoint. Headset power-cycle reconnect passed after immediate disconnect cleanup. Playback after reboot passed on the mini PC. Sleep, multipoint and update behavior remain unverified on hardware. |
| B5 · Install and restore | The test INF targets the XM5 Audio Sink. Release signing and the per-device product installer and rollback remain open. |
| B6 · Release testing | Rust checks, the worker safety regression test and INF validation run offline. Driver Verifier, golden air captures, latency and long-running soak tests remain open. |

USB fallback setup verifies protected directory ownership and write permissions before using elevated state. The broker pins the original process handle and its creation time, so a closed app cannot leave playback running under a recycled process ID. Legacy Barrot recovery selects the package from Windows' installed driver inventory.

22 November 2026 · Windows 11 build 26200 · Target Sony WH-1000XM5

| Experiment | Result |
| --- | --- |
| E1 Windows BR/EDR L2CAP | Winsock opened the socket but returned `WSA 10050` on local bind. The RFCOMM control opened and bound outside the command sandbox. No remote connection was attempted. |
| E2 USB HCI | Live HCI initialization and Classic inquiry passed on UGREEN `33FA:0010`. The probe handled the Barrot padding byte. The inquiry returned zero devices, and the original Windows Bluetooth driver was restored. |
| E3 Android golden trace | Awaiting a capture from an LDAC-capable Android phone and the headset. |
| E4 WASAPI loopback | Real audio captured at 48 kHz stereo. Endpoint volume and mute comparison remains open. |

## Current implementation

- UGREEN Barrot `33FA:0010` is the first hardware target. USB descriptor IDs enable the compatibility path for `0010` and sibling `0012`. An actual `0010` produced the extra extended-feature reply byte, and the probe accepted the next command response after discarding it. The regression test uses captured reply bytes and a placeholder for the discarded byte. [Linux btusb fix](https://github.com/torvalds/linux/commit/7722d6fb54e4)
- An offline integration test brings up separate L2CAP signalling and media channels, selects an advertised LDAC stereo rate, and exercises AVDTP Configure, Open, Start, Suspend and Close. The A2DP packetizer writes whole frames into RTP with an LDAC payload header and observes the peer media MTU. The test uses a simulated sink and synthetic media bytes. The first live streaming test requires an authenticated link and reference-encoded media or a completed encoder. [RFC 3550](https://www.rfc-editor.org/rfc/rfc3550#section-5.1) · [AOSP LDAC payload header](https://android.googlesource.com/platform/packages/modules/Bluetooth/+/cdb1c6dca4/system/stack/include/a2dp_vendor_ldac_constants.h)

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

The temporary WinUSB test on 22 November 2026 exported the existing signed Barrot package, selected the signed inbox `winusb.inf` with SetupAPI on the exact device instance, and probed the registered WinUSB interface. It restored `oem20.inf` and confirmed service `BTHUSB` was started. The controller answered without a firmware upload after the driver switch. A physical cold replug was outside this test.

```text
USB 33FA:0010, revision 8891
Reset:                    0e 04 01 03 0c 00
Read Local Version:       0e 0c 01 01 10 00 0d 04 02 0d e7 08 06 00
Read Local Features:      0e 0c 01 03 10 00 bf ee 49 fa db bf 7b 87
Read Local Ext Features:  0e 0e 01 04 10 00 00 02 bf ee 49 fa db bf 7b 87
Extra interrupt read:     one byte discarded
Read Buffer Size:         0e 0b 01 05 10 00 a7 02 ff 09 00 04 00
```

The controller reports HCI version `13`, revision `516`, manufacturer `0x08E7`, LMP version `13` and subversion `6`, matching the vendor driver information. Classic ACL buffer size is **679 bytes × 9 packets**. [Bluetooth SIG assigned numbers](https://www.bluetooth.com/specifications/assigned-numbers/)

A second temporary WinUSB run repeated these responses and then exercised `--inquiry`. The controller accepted General Inquiry and reported successful completion after a 10.24-second scan. It reported zero discoverable devices. No headset connection or pairing occurred. PnPUtil confirmed `oem20.inf` and `BTHUSB` were started after restoration. [Bluetooth SIG HCI Inquiry commands and events](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core_v7.0/out/en/host-controller-interface/host-controller-interface--hci--functional-specification.html)

With the WH-1000XM5 in pairing mode, the release executable sent HCI Remote Name Request via WinUSB to the Classic address already known to Windows. The headset returned `WH-1000XM5`. An earlier attempt made while the headset was connected to Windows could not restart the adapter to load WinUSB. Powering the headset off and replugging the adapter before assignment let the retry complete, and `oem20.inf` was restored and verified. [Bluetooth SIG HCI Remote Name Request](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core_v7.0/out/en/host-controller-interface/host-controller-interface--hci--functional-specification.html)

The live `--link` check opened and closed a Classic ACL link to the WH-1000XM5. The instrumented `--avdtp` retry then opened a link and wrote an L2CAP Connection Request on WinUSB. The headset asked for Bluetooth authentication before returning AVDTP capabilities. Disconnect and Reset returned WinUSB errors 31 and 433 after the unauthenticated attempt. PnPUtil confirmed the original Barrot driver and `BTHUSB` started after both tests.

The `--pair` command implements user-confirmed Secure Simple Pairing, authentication with an existing OpenLDAC bond, and encryption verification. Keys are stored under `%LOCALAPPDATA%\OpenLDAC\bonds` using current-user DPAPI, scoped to the controller and peer. The host sequence and encrypted storage have automated coverage. In the live test, the XM5 accepted ACL, then WinUSB returned error 31 while waiting for authentication events. Disconnect and Reset returned error 433. The test saved no bond, and PnPUtil verified that the original driver started again. The headset subsequently reconnected to Windows. The pairing probe logs event and opcode numbers without including Bluetooth addresses or keys. [Bluetooth SIG Secure Simple Pairing sequence](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core_v7.0/out/en/br-edr-controller/message-sequence-charts.html) · [Microsoft CryptProtectData](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata)

The updated probe alternates short reads from the event and ACL endpoints during authentication and keeps controller flow control state on the same session when it proceeds to AVDTP discovery. It discards data read before encryption verification and reports disconnect reasons and controller hardware error codes. The change builds on Windows and awaits a live pairing test.

The next live attempt opened the Classic link, sent Authentication Requested, and received events `0x1B`, `0x0F`, and `0x17`. The USB control write for Link Key Request Negative Reply (`0x040C`) failed with Windows error 31. Disconnect and Reset then failed with Windows error 22. The script restored `oem20.inf` with `BTHUSB` started. No bond or audio stream was established. The diagnostic now logs the failed command opcode and Command Status credits without logging command payloads. [Bluetooth SIG HCI commands and events](https://www.bluetooth.com/wp-content/uploads/Files/Specification/HTML/Core_v7.0/out/en/host-controller-interface/host-controller-interface--hci--functional-specification.html)

On 23 November, the retry with event reads prioritized passed Link Key Request Negative Reply, completed Secure Simple Pairing, enabled encryption, verified the encryption key size, and saved the bond with Windows DPAPI. The headset responded to L2CAP signalling, then the probe timed out before opening the AVDTP signalling channel. The original Windows driver was restored. The next attempt can reuse the saved OpenLDAC bond.

The saved bond authenticated successfully after switching drivers again. The XM5 had sent a request for extended L2CAP features during authentication. Keeping that request until encryption was verified and then answering it let both sides finish L2CAP configuration. The headset advertised LDAC stereo at 44.1, 48, 88.2 and 96 kHz, with a media MTU of 895 bytes. It accepted AVDTP Start for the 48 kHz reference clip. OpenLDAC sent 251 LDAC media packets at 660 kbps, and the listener confirmed hearing the tone. The test restored the Windows driver afterward.

A live Windows loopback run later sent 3,469 packets in 30 seconds using the native 660 kbps encoder. The listener heard their music and reported cutouts. The sender logged 35 clock resyncs and peak step times of 7.6 ms for capture, 112.9 ms for encoding, and 109.7 ms for USB. The new sender separates capture and encoding from USB with a bounded packet queue. Both threads request Windows MMCSS Pro Audio scheduling. [Microsoft multimedia scheduling](https://learn.microsoft.com/en-us/windows/win32/procthread/multimedia-class-scheduler-service)

The buffered build played the user's Windows music for 30 seconds at 660 kbps. It sent 3,751 packets with zero clock resyncs and two full-queue drops. The longest capture, encoding, and USB steps were 0.1, 1.0, and 20.8 ms. The listener reported steady playback. A separate local copy of that executable is available for longer listening sessions. The timed test restored the Barrot driver.

A 30-second follow-up with the same build at 990 kbps sent 5,626 packets with zero clock resyncs and four full-queue drops. The longest capture, encoding, and USB steps were 0.1, 0.8, and 23.1 ms. The listener reported steady playback and similar sound at the two bitrates. The timed test restored the Barrot driver. Longer playback is still unverified.

The release diagnostic accepts a reference-encoded clip and negotiates separate AVDTP signalling and media channels after authentication. The clip is packetized against the media MTU and paced from the frame sample count. Automated tests exercise packet sizes, sample timestamps, distinct channel handling, and malformed clips. AOSP-generated clips at both bitrates passed input validation. The live reference test used the 660 kbps clip.

The experimental live path connects native WASAPI loopback to OpenLDAC's 48 kHz stereo encoder, packetizes the encoded frames, and paces them against a monotonic sample clock. It supports 16-, 24-, and 32-bit integer PCM and 32-bit float stereo mixes at 48 kHz, and synthesizes silent frames when capture supplies no audio. It uses the default Windows multimedia output. In a local CPU-only test, the release encoder processed 10 seconds of stereo broadband PCM in 0.85 seconds with a 1.17 ms 99th-percentile encode time for a 2.67 ms hop. That measurement excludes audio capture, USB, and radio scheduling.

1. Identify the adapter with `pnputil /enum-devices /connected /deviceid 'USB\VID_33FA&PID_0010' /deviceids /services /interfaces`. If any mouse or keyboard depends on this radio, use a wired or independent input device during the test.
2. Record the current driver binding. Temporarily bind the identified adapter to WinUSB and register a WinUSB device interface. Check its service and interface path with `pnputil /enum-devicetree '<device instance ID>' /services /interfaces`.
3. Pass the exact enabled interface path to the example. It resets the controller and reports its USB identity, HCI version, features and Classic ACL buffer limits. Add `--inquiry` to run a Classic Bluetooth discovery scan and report the count. Save the output, then restore the original driver binding for regular Windows Bluetooth.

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
