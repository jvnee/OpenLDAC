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

Setup records the certificate memberships it adds in protected recovery state.
It retains trust while a driver may be loaded or recovery is pending. After a
restart, a subsequent removal can clean up recorded additions once the drivers
are stopped and the headset binding is verified. Pre-existing trust is preserved.
Staged driver packages remain installed. Test Mode
permits locally test-signed drivers to load. A trusted local certificate is not
Microsoft production approval.

USB builds embed a manifest of their playback scripts, engine and codec DLLs.
The app verifies those files before requesting elevation. Background stop signals
and driver recovery records stay in administrator-owned state. The unsigned app
still needs to come from a trusted download source.

The source and reachable Git history are scanned for credential patterns and
sensitive filenames. `.env` variants, pairing keys, captures and build folders
are excluded from normal Git additions. Review the [audit record](docs/AUDIT.md)
for implementation evidence and pending hardware acceptance.

The preview installer was repackaged after a binary audit found personal source
and symbol folder paths inside its compressed driver images. Driver executable
sections and the audio service were preserved. The revised package uses a fresh
local test certificate and updated checksums. No matching credentials or private
keys were found. Release scans now inspect driver images and compressed entries.

## Reporting

Do not put credentials, pairing keys, memory dumps, or complete personal logs in
a public issue. Use GitHub's private vulnerability reporting option in this
repository's Security tab if it is available. If it is unavailable, open an issue
asking for a private reporting channel without including exploit details.

For ordinary playback bugs, include the Windows build and hardware model and
remove account names and Bluetooth addresses from logs.
