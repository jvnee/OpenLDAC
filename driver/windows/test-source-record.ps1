[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$source = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'source_record.h') -Raw
$body = $source.Substring($source.IndexOf('{') + 1)
$record = [byte[]]@([regex]::Matches($body, "0x([0-9a-fA-F]+)|'([^'])'") | ForEach-Object {
    if ($_.Groups[1].Success) { [Convert]::ToByte($_.Groups[1].Value, 16) }
    else { [byte][char]$_.Groups[2].Value }
})

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class OpenLdacSourceRecordTest {
    delegate bool AttributeCallback(uint id, IntPtr value, uint length, IntPtr context);
    [DllImport("bthprops.cpl", SetLastError=true)]
    static extern bool BluetoothSdpEnumAttributes(byte[] stream, uint length, AttributeCallback callback, IntPtr context);
    public static Dictionary<uint,byte[]> Read(byte[] record) {
        var attributes = new Dictionary<uint,byte[]>();
        bool invalid = false;
        AttributeCallback callback = (id, value, length, context) => {
            if(length>512 || attributes.ContainsKey(id)) { invalid=true; return false; }
            var bytes = new byte[length];
            Marshal.Copy(value,bytes,0,bytes.Length);
            attributes.Add(id,bytes);
            return true;
        };
        if(!BluetoothSdpEnumAttributes(record,(uint)record.Length,callback,IntPtr.Zero) || invalid)
            throw new InvalidOperationException("Windows rejected the A2DP source SDP record.");
        return attributes;
    }
}
'@

$attributes = [OpenLdacSourceRecordTest]::Read($record)
# These are the assigned A2DP Source UUID and AVDTP protocol descriptors,
# including the signalling PSM and the supported protocol/profile version.
$expected = @{
    0x0001 = '35-03-19-11-0A'
    0x0004 = '35-10-35-06-19-01-00-09-00-19-35-06-19-00-19-09-01-03'
    0x0005 = '35-03-19-10-02'
    0x0009 = '35-08-35-06-19-11-0D-09-01-03'
    0x0100 = '25-08-4F-70-65-6E-4C-44-41-43'
    0x0311 = '09-00-01'
}
if ($attributes.Count -ne $expected.Count) { throw 'Unexpected source service attributes.' }
foreach ($id in $expected.Keys) {
    if (-not $attributes.ContainsKey([uint32]$id) -or
        [BitConverter]::ToString($attributes[[uint32]$id]) -ne $expected[$id]) {
        throw ('Incorrect source service attribute 0x{0:X4}.' -f $id)
    }
}
'Windows accepted all six A2DP source service attributes.'
