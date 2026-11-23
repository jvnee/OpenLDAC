[CmdletBinding()]
param([switch] $IncludeAddresses)

$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

public static class OpenLdacDiscovery
{
    [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode)]
    private static extern uint CM_Get_Device_Interface_List_SizeW(out uint size, ref Guid guid, string device, uint flags);

    [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode)]
    private static extern uint CM_Get_Device_Interface_ListW(ref Guid guid, string device, [Out] char[] paths, uint size, uint flags);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern SafeFileHandle CreateFileW(string path, uint access, uint share, IntPtr security,
        uint disposition, uint flags, IntPtr template);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool DeviceIoControl(SafeFileHandle device, uint code, IntPtr input, uint inputSize,
        [Out] byte[] output, uint outputSize, out uint returned, IntPtr overlapped);

    public static byte[] Read()
    {
        var guid = new Guid("20ed7d8d-b7fe-443b-9ccd-8e7572febb87");
        uint size;
        uint result = CM_Get_Device_Interface_List_SizeW(out size, ref guid, null, 0);
        if (result != 0 || size < 2 || size > 32768)
            throw new InvalidOperationException("No present OpenLDAC profile probe was found.");
        var buffer = new char[size];
        result = CM_Get_Device_Interface_ListW(ref guid, null, buffer, size, 0);
        if (result != 0)
            throw new InvalidOperationException("The profile probe changed during enumeration. Retry the read.");
        string[] paths = new string(buffer).Split(new[] { '\0' }, StringSplitOptions.RemoveEmptyEntries);
        if (paths.Length != 1)
            throw new InvalidOperationException("Connect exactly one XM5 with the test profile bound.");
        using (var handle = CreateFileW(paths[0], 0x80000000, 3, IntPtr.Zero, 3, 0, IntPtr.Zero))
        {
            if (handle.IsInvalid) throw new Win32Exception(Marshal.GetLastWin32Error());
            var reply = new byte[704];
            uint returned;
            if (!DeviceIoControl(handle, 0x226000, IntPtr.Zero, 0, reply, (uint)reply.Length, out returned, IntPtr.Zero))
                throw new Win32Exception(Marshal.GetLastWin32Error());
            int length = (int)returned;
            if (length < 34 || length > reply.Length || BitConverter.ToUInt32(reply, 0) != 1
                || BitConverter.ToUInt32(reply, 4) != length - 32 || BitConverter.ToUInt32(reply, 28) != 0
                || reply[32] != 0x12 || reply[33] != 1 || (length & 1) != 0)
                throw new InvalidOperationException("Malformed or incompatible profile probe reply.");
            Array.Resize(ref reply, length);
            return reply;
        }
    }
}
'@
$reply = [OpenLdacDiscovery]::Read()
$result = [ordered]@{
    Abi = [BitConverter]::ToUInt32($reply, 0)
    SendMtu = [BitConverter]::ToUInt16($reply, 24)
    ReceiveMtu = [BitConverter]::ToUInt16($reply, 26)
    Endpoints = ($reply.Length - 34) / 2
    AvdtpDiscoverReply = [BitConverter]::ToString($reply, 32)
}
if ($IncludeAddresses) {
    $result.LocalAddress = '{0:X12}' -f [BitConverter]::ToUInt64($reply, 8)
    $result.PeerAddress = '{0:X12}' -f [BitConverter]::ToUInt64($reply, 16)
}
[pscustomobject]$result
