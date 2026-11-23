# Windows Bluetooth profile bridge ABI

The experimental profile can discover AVDTP endpoints and carry signalling and media packets over the Windows-owned radio. It does not expose a Windows audio endpoint.

## Discovery request, version 1

- Device interface GUID `20ed7d8d-b7fe-443b-9ccd-8e7572febb87`.
- IOCTL `0x226000`, using `FILE_DEVICE_UNKNOWN` with function `0x800`, `METHOD_BUFFERED` and `FILE_READ_ACCESS`.
- Access is limited to Windows administrators and Local System. The caller passes no input. The profile uses only the remote device of its own enumerated Bluetooth child.
- Pass a 704-byte output buffer. The fixed header is 32 bytes, followed by up to 672 bytes of AVDTP Discover response.

All header integers are little-endian.

| Offset | Type | Value |
| ---: | --- | --- |
| 0 | u32 | ABI version, `1` |
| 4 | u32 | Length of the AVDTP response |
| 8 | u64 | Windows radio’s Bluetooth address, low 48 bits |
| 16 | u64 | Paired remote Bluetooth address, low 48 bits |
| 24 | u16 | Outbound L2CAP MTU |
| 26 | u16 | Inbound L2CAP MTU |
| 28 | u32 | Reserved, zero |
| 32 | bytes | Single AVDTP Discover accept for transaction 1 |

On failure the request returns a Windows error and no reply. The caller checks the byte count, version, reserved field, response length and AVDTP header before interpreting the reply. The test client omits addresses unless explicitly requested.

## L2CAP bridge, version 1

Bridge requests use `METHOD_BUFFERED`, `FILE_READ_ACCESS | FILE_WRITE_ACCESS`, and the same device interface. The PnP device allows one open file at a time. It never takes a peer address or arbitrary PSM from user mode. Both channels belong to the paired device represented by the Windows Bluetooth profile and use AVDTP PSM `0x0019`.

Each request starts with an eight-byte little-endian header containing the ABI version as a u32 followed by the channel index as a u32. Channel zero is signalling. Channel one is media and can open only after signalling.

| IOCTL | Input after the header | Output |
| --- | --- | --- |
| `0x22e004` Open | None | Eight bytes containing ABI u32, transmit MTU u16, receive MTU u16 |
| `0x22e008` Send | One L2CAP payload | None |
| `0x22e00c` Receive | None | One L2CAP payload, up to 672 bytes |
| `0x22e010` Close | None | None |
| `0x22e014` Poll signalling | None | One signalling payload, up to 672 bytes, or a timeout |

The driver checks the request size and ABI, validates channel indices and MTUs, and clears the receive buffer before forwarding a request. Receive uses a two-second Bluetooth timeout. Poll uses a five-millisecond Bluetooth timeout and requires channel zero. Requests are serialized in a passive-level queue. Closing signalling or cleaning up the file closes media first. Leaving the powered state invalidates both channels. User mode must reopen and renegotiate after a lost link. This revision handles outbound L2CAP setup and replies to peer AVDTP Start and Suspend on the open channel. Inbound L2CAP connection setup and simultaneous open are still pending.

The VM procedure and current hardware evidence are in [STATUS.md](STATUS.md).
