# Driver signing and Test Mode

The native OpenLDAC preview needs Test Mode. It has local test signatures on
both kernel drivers. Those signatures identify the test package; Microsoft has
not approved it for normal Windows deployment.

If you turn Test Mode off and restart, expect Windows to block these drivers.
Remove native OpenLDAC and restore the Windows headset driver first.

## Secure Boot

The native preview needs Secure Boot off because it loads locally test-signed
kernel drivers through Test Mode. Keep it off while using that preview. The
installer does not change the setting for you.

The older WinUSB fallback can run with Secure Boot on. It uses Microsoft's
existing signed WinUSB driver and assigns the Bluetooth adapter to OpenLDAC.
The two paths have different driver requirements; turn off native playback and
restore its drivers before switching between them.

## What the certificate does

Installing a certificate in Trusted Root Certification Authorities tells Windows
to trust certificates that chain to it. It does not grant a software license,
make a license unlimited, or submit a kernel driver to Microsoft.

A file can have a valid Authenticode signature and still fail Windows kernel
driver policy. The preview installer asks before adding its test certificates
to Local Machine trust. Their private keys are discarded during packaging.

The dartraiden instructions describe a different product's files and license
behavior. We have not verified that program. Its certificate cannot provide
Microsoft approval for OpenLDAC. Do not import it for this project.

## Running without Test Mode

For normal deployment on current Windows, new kernel drivers need signing through
Microsoft's hardware developer portal. An EV certificate is required to establish
the dashboard account. The current preview has not been submitted for production
signing.

A user-mode Bluetooth stack can use Microsoft's already-signed WinUSB driver.
That avoids distributing a new Bluetooth kernel driver, but assigns the radio to
the application. Windows Bluetooth cannot use that radio until it is restored.
OpenLDAC's older USB fallback does this. The native preview keeps the radio on
its Windows driver and installs an audio profile plus an audio output.

For this build, choose between the native preview in Test Mode and the older USB
fallback with its adapter handoff. There is no certificate-import step that turns
the native preview into a Microsoft-signed release.

Sources: [Microsoft driver signing policy](https://learn.microsoft.com/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-),
[loading test-signed drivers](https://learn.microsoft.com/windows-hardware/drivers/install/the-testsigning-boot-configuration-option).
