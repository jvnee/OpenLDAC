# Security

OpenLDAC's native preview installs test-signed kernel drivers and a LocalSystem
audio service. Use it on a PC where you accept experimental driver testing.
The installer does not change boot policy or disable Windows protections.

Download builds from this repository's Releases page and compare the EXE's
SHA-256 with the attached checksum file. The setup EXE is unsigned. Its embedded
file manifest detects damaged payloads; the manifest does not authenticate a
download from an unrelated source.

Setup extracts files into an administrator-owned directory under Program Files.
The service executable directory allows writes only by Administrators and
LocalSystem. Driver access is restricted to administrators and LocalSystem.
The elevated process validates the selected headset against Windows device
enumeration before binding its driver. It verifies both the OpenLDAC and Windows
restore driver models before installation.

Setup leaves its test certificates and staged driver packages installed after
removal because a loaded driver can still need them until restart. Test Mode
permits locally test-signed drivers to load. A trusted local certificate is not
Microsoft production approval.

## Reporting

Do not put credentials, pairing keys, memory dumps, or complete personal logs in
a public issue. Use GitHub's private vulnerability reporting option in this
repository's Security tab if it is available. If it is unavailable, open an issue
asking for a private reporting channel without including exploit details.

For ordinary playback bugs, include the Windows build and hardware model and
remove account names and Bluetooth addresses from logs.
