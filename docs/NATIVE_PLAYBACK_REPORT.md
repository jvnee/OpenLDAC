# Native Windows playback test

28 November 2026, Windows 11 build 26200, UGREEN Barrot 33FA:0010,
Sony WH-1000XM5. The owner approved diagnostic driver testing on the mini PC.

## Confirmed

- The radio remained on Windows BTHUSB. This run did not take over the adapter
  with WinUSB or replace the Windows Bluetooth pairing mechanism.
- Windows paired the XM5 after its stale bond was removed. The replacement
  profile targets only this headset's Audio Sink child.
- The native WaveRT output opened at 48 kHz. The four-second native Bluetooth
  tone submitted 1,500 LDAC frames and was confirmed audible.
- The native background service played Windows music from Headphones
  (OpenLDAC Audio) with the desktop app closed.
- After packet batching and pacing changes, the listener reported steady
  playback and good sound. Windows volume and mute both controlled the XM5.

## Timing results

These values measure codec payload submitted successfully to the Windows
Bluetooth profile. They exclude RTP and Bluetooth overhead and do not measure
RF retransmissions or the headset's acoustic output.

| Ten-second window | Codec payload | Media packets | Capture underruns | Buffer clock resets | Peak lateness | Peak send |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 23:04:21 | 988.1 kbps | 1,872 | 0 | 3 | 6.1 ms | 10.7 ms |
| 23:04:31 | 990.5 kbps | 1,876 | 0 | 1 | 10.0 ms | 15.0 ms |
| 23:04:41 | 990.1 kbps | 1,876 | 0 | 0 | 4.0 ms | 8.9 ms |
| 23:04:51 | 990.1 kbps | 1,876 | 0 | 0 | 13.5 ms | 14.6 ms |
| 23:05:01 | 990.1 kbps | 1,876 | 0 | 0 | 6.0 ms | 11.3 ms |
| 23:05:11 | 990.1 kbps | 1,876 | 0 | 0 | 6.2 ms | 7.4 ms |

The earlier single-thread service had a 450.9 kbps window with 21 underruns.
Separating capture/encoding and delivery improved playback, but a 672-byte media
MTU still required one write per LDAC frame. The revised bridge negotiates up to
895 bytes on the media channel. Two 330-byte frames and their 13-byte RTP/LDAC
header fit in 673 bytes, halving write frequency at the same codec bitrate.
Signalling retains its separate channel and 672-byte limit.

The capture thread maintains a 40 ms PCM reserve and produces encoded frames on
the sample clock. A bounded 48-hop queue separates it from the delivery thread,
which primes with twelve hops. Both threads use MMCSS; their timer-resolution
requests are released when they exit. No extra lossy encode stage is introduced
by grouping frames. LDAC itself remains a lossy codec at every preset.

## Bugs found during this test

- The old kernel memory helper compiled into a recursive `memset` call, hanging
  Windows Audio while clearing a playback buffer. Volatile stores fixed it.
- A stale Bluetooth pairing prevented both the native probe and the Microsoft
  audio driver from connecting. Re-pairing through Windows restored the bond.
- The client ignored the XM5's incoming AVDTP Discover. It now replies without
  consuming its own pending transaction. The captured command has regression
  coverage.
- BthPort in this Windows build forwards the BRB timeout to `KeSetTimer`.
  Positive millisecond literals expired immediately. Negative relative 100 ns
  intervals fixed negotiation. A focused C test checks the conversion.
- Empty capture intervals were being encoded as silence. A PCM reserve and
  independent paced producer removed that behavior.

## Reconnect test

The first power-cycle test connected without music. Restarting only the profile did not recover it; restarting the Windows radio did. The driver now queues passive channel cleanup directly from the remote-disconnect indication. With version 0.0.14.0, both close BRBs returned success at 23:19:35, negotiation restarted at 23:19:39, and the listener confirmed music returned without opening the app or touching Windows. The following ten-second window measured 990.1 kbps with zero underruns and zero buffer clock resets.

## Still to verify

The listener confirmed playback after restarting Windows, signing in, and turning the XM5 on with the app closed. One headset power-cycle test also passed. Repeated reconnects, sleep/resume,
long-running playback, other rates and other adapters/headsets are not yet
accepted. The kernel packages are locally test-signed, not Microsoft release
signed. After the reconnect passed, both kernel services were enabled for Plug and Play startup and the native service kept on automatic start for the reboot test, which passed. Service registration by itself
does not establish acceptance on other machines.

The current installed service is OpenLDACNativeLab under Program Files. It uses
the dedicated OpenLDAC render endpoint rather than capturing unrelated default
outputs. The service executable directory allows writes only by Administrators
and Local System.
