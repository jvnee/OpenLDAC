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

## Native lifetime and codec recovery changes

The three open implementation findings now have source fixes and local checks.

- Permanent removal has its own cleanup callback, separate from sleep. Callback
  routing uses driver-wide registration cookies that are never reused. Revoking
  a cookie under the registry lock drains admitted callbacks and makes later
  deliveries harmless, including failed lower-stack unregister. Teardown requests
  and their timers are allocated before registrations are exposed. Driver-owned
  Bluetooth interface references are released after local routing is revoked.
- OPEN has a cancelable parent request and a separately owned lower request.
  Cancellation wakes the wait for incoming work or the profile lock. A submitted
  BRB is canceled and drained before its buffers or request are released. The
  service uses overlapped I/O and requests cancellation on shutdown. Cancellation
  that races successful channel creation leaves cleanup ownership with the normal
  file/session cleanup path.
- Auto selection cleans up an Open rejection with Abort. A rejected media MTU
  causes Close, or Abort if Close is rejected, and waits for L2CAP disconnection
  before reusing the media CID. Cleanup failure and malformed responses remain
  fatal. Explicit selection never changes to a different codec. Negotiation runs
  through the same module in the USB engine and scripted-peer tests.

The native lifetime regression exercises the actual callback-routing and lower
request ownership helpers with stale callbacks, cookie exhaustion, cancellation
before and during submission, failed submission, inline completion and timeout
with completion drain. The WDK build compiles the integrated driver paths.

BthPort can refuse unregister or cancellation. Local cookie revocation protects
OpenLDAC state without claiming the remote registration was removed. Cancellation
keeps buffers alive until actual lower completion, so a noncompleting lower driver
can still delay shutdown. Hardware testing must cover unplug while active and
suspended, profile rebinding, and stop racing channel open. These acceptance
checks are pending. The initial installation results are recorded below.

- [Bluetooth Echo sample](https://learn.microsoft.com/en-us/samples/microsoft/windows-driver-samples/bluetooth-echo-l2cap-profile-driver/)
- [Synchronous internal requests](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/wdfiotarget/nf-wdfiotarget-wdfiotargetsendinternalioctlotherssynchronously)
- [Cancellation and completion ownership](https://learn.microsoft.com/en-us/windows-hardware/drivers/wdf/synchronizing-cancel-and-completion-code)

## Verification and privacy

The workspace Rust suite passed 94 tests. Strict Clippy and formatting checks
passed. Both Windows app source sets compiled. Mock recovery, runtime integrity,
adapter identity, merge-only secret detection, slider, branding, session safety
and desktop companion checks were exercised.

The refreshed GitHub branches and tags were fetched before scanning reachable
history. No matching credentials, private-key files, `.env` variants, personal
Windows paths or desktop names were found. Scanner matches are reported with
values withheld. This is pattern-based verification and cannot prove that every
possible secret format is absent. Private captures and pairing data remain in
ignored local folders.

Hardware acceptance of the modified USB routing, kernel lifetime, recovery,
certificate lifecycle and startup paths remains pending.

## Initial hardware acceptance

On the Barrot USB adapter and the saved XM5 profile, the acceptance service and
driver hashes were checked against the staged package. Windows reported a healthy
version `0.0.16.0` native profile with problem code zero. The adapter remained on
Microsoft's BTHUSB driver. Three service-stop cycles during connection setup with
the headset off completed in 9,892 ms, 9,824 ms and 9,471 ms. The service was left
running afterward. The measured shutdown was bounded on this controller.
Lower-driver cancellation took several seconds.

The first acceptance package reused the old driver version and Windows retained
its cached binary. The diagnostic update therefore uses a new driver version and
the Microsoft kernel linker used by the working native build. The build helper
prefers that linker when it is available locally; its LLVM fallback is explicitly
experimental. Installed hashes must match before an acceptance result is counted.

The user deferred listening tests. Audible playback, power-on reconnect, active
and suspended adapter removal, profile rebinding and sleep/resume remain pending.
These preliminary hardware checks do not establish those outcomes. The new native
kernel remains outside the public installer until those checks finish.

### Listening follow-up and capture correction

The subsequent listening test confirmed Windows volume/mute and headset
pause/play/next/previous controls. Playback initially had brief clicks and
cutouts, which returned during a power-on reconnect. The acceptance result was
therefore kept open. Measurements showed PCM clock resets, occasional underruns
and encoded queue drops during stream setup.

Capture now preserves queued audio across WASAPI discontinuity notifications.
It consults device positions only to fill bounded, explicitly flagged gaps.
Continuous packets never synthesize silence from position changes. Encoding
starts after the Bluetooth Start transaction, preventing setup delays from
overflowing the encoded queue. The active threads request high MMCSS audio
priority and the WASAPI buffer retains 200 ms of capture headroom. Retry polling
after a connection failure was reduced from two seconds to 300 ms.

After these corrections, the user confirmed steady music without clicks and
clean recovery after a service restart with the XM5 left on. Recent three-second
windows held approximately 990 kbps with zero underruns, encoded queue drops,
inserted silence, discarded PCM frames or extra clock resets. One initial PCM
reset establishes the capture clock. Earlier timestamp-padding behavior was
corrected after reconnect testing exposed unnecessary padding on continuous
packets. Regression tests cover that case, real gaps, invalid/rewound positions
and empty capture packets.

Further XM5 power-button cycles are excluded because the user reported an
unreliable button. The user also confirmed automatic, steady recovery after
unplugging the UGREEN adapter for five seconds during playback, and separately
after pausing playback, unplugging and reconnecting the adapter, then resuming.
Windows sleep/resume also returned automatically and remained steady with the
headset left on. The latest measured windows showed approximately 990 kbps,
zero underruns, zero queue drops and no additional PCM resets. Profile rebinding
remains a separate acceptance check. These measurements establish behavior on
this test PC and headset. The workspace's 99 Rust tests, strict Clippy checks
and formatting checks passed after the capture changes.

## Release privacy correction

The expanded binary scan found personal source and symbol folder paths in the
previous installer's compressed driver images. The earlier scan skipped `.sys`
and compressed entries, so a clean source-history result did not cover that
payload. No matching credential or private key was found.

The same preview release was updated with an installer whose driver executable
sections and audio service are unchanged. Source/debug metadata was reduced to
basenames, driver catalogs and local test certificates were regenerated, and the
new public installer hash was verified after upload. SHA256SUMS.txt was updated.
The new kernel cancellation/rundown implementation is source-only pending hardware
acceptance. Existing downloads may remain in browser caches or local folders.

Release scans now inspect all file types, zip entries and sensitive filenames,
with bounded archive expansion. Regression cases cover driver metadata, compressed
secrets, `.env` variants, pairing keys and diagnostic captures. Build scripts map
source paths, emit PDB basenames, omit debug symbols from public driver packages,
and scan native payloads before embedding them in the installer.

The background launcher now passes the scheduled-session flag so disable reaches
its protected stop marker while retaining launcher lifetime tracking. OEM driver
exports are isolated per transaction, and a reused OEM number cannot clear recovery
without matching the original package hash. Both fixes have regressions through
the actual launcher or recovery function using safe fixture processes and files.
