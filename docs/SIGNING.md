# Driver signing and Test Mode

The native serein preview needs Test Mode. It has local test signatures on
both kernel drivers. Those signatures identify the test package; Microsoft has
not approved it for normal Windows deployment.

If you turn Test Mode off and restart, expect Windows to block these drivers.
Remove native serein and restore the Windows headset driver first.

## Secure Boot

The native preview needs Secure Boot off because it loads locally test-signed
kernel drivers through Test Mode. Keep it off while using that preview. The
installer does not change the setting for you.

The USB app can run with Secure Boot on. It uses Microsoft's
existing signed WinUSB driver and assigns the Bluetooth adapter to serein.
The two paths have different driver requirements. The next desktop bundle has
mode-switch controls; with an older download, restore the current playback path
before using the other app.

## What the certificate does

The native installer asks before adding serein's local test certificates to the
machine certificate stores. They let Windows verify the bundled test signatures
while Test Mode is enabled. Their private keys are discarded during packaging.
They are not Microsoft production signatures.

## Running without Test Mode

For normal deployment on current Windows, new kernel drivers need signing through
Microsoft's hardware developer portal. An EV certificate is required to establish
the dashboard account. The current preview has not been submitted for production
signing.

A user-mode Bluetooth stack can use Microsoft's already-signed WinUSB driver.
That avoids distributing a new Bluetooth kernel driver, but assigns the radio to
the application. Windows Bluetooth cannot use that radio until it is restored.
serein's USB app does this. The native preview keeps the radio on
its Windows driver and installs an audio profile plus an audio output.

Choose the native preview in Test Mode or the USB app with its adapter handoff.
The native preview has not completed production signing.

Sources: [Microsoft driver signing requirements](https://learn.microsoft.com/windows-hardware/drivers/dashboard/code-signing-reqs),
[loading test-signed drivers](https://learn.microsoft.com/windows-hardware/drivers/install/the-testsigning-boot-configuration-option).
