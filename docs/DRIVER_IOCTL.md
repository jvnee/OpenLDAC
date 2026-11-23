# Windows Bluetooth profile probe ABI

This ABI is for the experimental Windows-owned-radio probe. It discovers AVDTP endpoints on an authenticated link. It does not expose a PCM endpoint or carry playback.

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

The VM procedure and current hardware evidence are in [STATUS.md](STATUS.md).
