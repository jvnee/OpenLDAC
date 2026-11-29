# Security and playback audit

Reviewed against `d46bc26` and the subsequent local fixes. Source verification
used the local Windows toolchain. These checks do not establish hardware acceptance.

## Implemented changes

- Runtime files are checked against a manifest embedded in the USB app.
- Damaged protected runtimes can be replaced from verified staging.
- Background stop signals use protected state and are changed after elevation.
- Setup and USB driver operations share a lock held by the process doing the work.
- Background pairing checks use the selected adapter's recorded controller identity.
- Driver recovery records include exported package hashes and verify the restored INF.
- Native removal handles independent cleanup failures and reports absent or reboot-pending headset recovery.
- Orphan service files can be cleaned up after the SCM record has disappeared.
- Native setup records added certificate memberships and pending driver recovery durably.
- The native setup window identifies the bound headset and distinguishes partial installation.
- USB negotiation answers incoming capability commands during exchange, media opening and playback.
- Codec selection retries rejected configurations across compatible candidates.
- PipeWire Opus capability replies distinguish the advertised and selected coupled-stream fields.
- RTP timestamps retain source time after producer queue drops.
- Paused USB playback clears stale live bitrate. Native idle and underrun suspension reset measurement windows.
- Builds reject stale optional codecs. CI includes runtime integrity, adapter bond, recovery and merge-history scanner regressions.

## Native release blockers

Two high-priority findings remain unresolved. The timeout and power-transition
experiments were reverted after review because they did not establish safe cleanup.

1. Permanent removal can retain Bluetooth callback registrations and references.
   The replacement needs permanent-removal rundown distinct from sleep, stable
   callback contexts, an ingress gate, preallocated teardown requests and release
   only after successful unregister/close or an established callback cutoff.
2. A service stop cannot cancel an already dispatched synchronous OPEN. The
   shutdown flag prevents subsequent requests but does not bound an operation
   already waiting on incoming work or BthPort. This needs request cancellation
   with explicit completion ownership and buffers retained until completion.

These changes require an implementation and fault-injection checks before native
release packaging, followed by active unplug, suspended unplug, profile rebinding,
and shutdown racing OPEN submission and completion. No new kernel driver was
installed during this audit.

Microsoft's contracts explain why a timed-out request or a stopped I/O target
cannot be used as proof that callbacks have ended. The implementation should
follow the documented request cancellation and Bluetooth registration lifetimes.

- [Bluetooth Echo sample](https://learn.microsoft.com/en-us/samples/microsoft/windows-driver-samples/bluetooth-echo-l2cap-profile-driver/)
- [Synchronous internal requests](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/wdfiotarget/nf-wdfiotarget-wdfiotargetsendinternalioctlotherssynchronously)
- [Cancellation and completion ownership](https://learn.microsoft.com/en-us/windows-hardware/drivers/wdf/synchronizing-cancel-and-completion-code)

## Verification and privacy

The workspace Rust suite passed 87 tests. Strict Clippy and formatting checks
passed. Both Windows app source sets compiled. Mock recovery, runtime integrity,
adapter identity, merge-only secret detection, slider, branding, session safety
and desktop companion checks were exercised.

The refreshed GitHub branches and tags were fetched before scanning reachable
history. No matching credentials, private-key files, `.env` variants, personal
Windows paths or desktop names were found. Scanner matches are reported with
values withheld. This is pattern-based verification and cannot prove that every
possible secret format is absent. Private captures and pairing data remain in
ignored local folders.

Hardware acceptance of the modified USB routing, recovery, certificate lifecycle
and startup paths remains pending. Auto selection currently recovers explicit
SetConfiguration rejection. Open rejection or an insufficient media MTU still
ends the attempt and needs a separate cleanup-and-retry implementation.
