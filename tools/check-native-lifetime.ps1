[CmdletBinding()]
param([Parameter(Mandatory)][string]$Zig)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$zigPath=(Resolve-Path -LiteralPath $Zig).Path
$output=Join-Path $root 'target/native-lifetime-check'
New-Item -ItemType Directory -Force -Path $output | Out-Null
$headers=Join-Path (Split-Path -Parent $zigPath) 'lib/include'
$object=Join-Path $output 'check.obj'
$exe=Join-Path $output 'check.exe'
& $zigPath cc -target x86_64-windows-msvc -nostdlib -nostdinc -isystem $headers -ffreestanding -c -O2 -fno-stack-protector -Wall -Wextra -Werror (Join-Path $root 'driver/windows/test_native_lifetime.c') -o $object
if($LASTEXITCODE){throw 'Native lifetime check compilation failed.'}
& $zigPath lld-link /entry:main /subsystem:console /nodefaultlib "/out:$exe" $object
if($LASTEXITCODE){throw 'Native lifetime check linking failed.'}
& $exe
if($LASTEXITCODE){throw 'Native lifetime fault injection failed.'}
'Callback token revocation, late callbacks, cookie exhaustion and lower-request cancel/drain races passed.'
