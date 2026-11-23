using System;
using System.Globalization;
using System.Management;
using System.Runtime.InteropServices;

internal sealed class PeerStatus {
    public readonly bool Connected;
    public readonly int? Battery;

    public PeerStatus(bool connected, int? battery) {
        Connected = connected;
        Battery = battery;
    }
}

internal static partial class Devices {
    internal static PeerStatus Status(string id, bool readBattery) {
        ulong address;
        if (!ulong.TryParse(id, NumberStyles.HexNumber, CultureInfo.InvariantCulture, out address))
            return new PeerStatus(false, null);
        int searchSize = sizeof(int);
        IntPtr radio;
        IntPtr search = BluetoothFindFirstRadio(ref searchSize, out radio);
        if (search == IntPtr.Zero) return new PeerStatus(false, null);
        try {
            do {
                var info = new BluetoothDevice { Size = Marshal.SizeOf(typeof(BluetoothDevice)), Address = address };
                bool connected;
                try { connected = BluetoothGetDeviceInfo(radio, ref info) == 0 && info.Connected; }
                finally { CloseHandle(radio); }
                if (connected) return new PeerStatus(true, readBattery ? Battery(id) : null);
            } while (BluetoothFindNextRadio(search, out radio));
        } finally { BluetoothFindRadioClose(search); }
        return new PeerStatus(false, null);
    }

    private static int? Battery(string id) {
        try {
            using (var search = new ManagementObjectSearcher("SELECT PNPDeviceID FROM Win32_PnPEntity WHERE PNPClass = 'Bluetooth'"))
            using (var devices = search.Get()) {
                foreach (ManagementObject device in devices) {
                    using (device) {
                        var instance = device["PNPDeviceID"] as string;
                        if (instance == null || (!instance.StartsWith(@"BTHENUM\DEV_" + id + @"\", StringComparison.OrdinalIgnoreCase)
                            && !instance.StartsWith(@"BTHLE\DEV_" + id + @"\", StringComparison.OrdinalIgnoreCase))) continue;
                        uint node;
                        if (CM_Locate_DevNode(out node, instance, 0) != 0) continue;
                        var key = new DeviceProperty { Format = new Guid("104ea319-6ee2-4701-bd47-8ddbf425bbe5"), Id = 2 };
                        var bytes = new byte[sizeof(uint)];
                        uint size = (uint)bytes.Length, type;
                        if (CM_Get_DevNode_Property(node, ref key, out type, bytes, ref size, 0) != 0) continue;
                        if (type == 0x03 && size == 1 && bytes[0] <= 100) return bytes[0];
                        if (type == 0x07 && size == 4 && BitConverter.ToUInt32(bytes, 0) <= 100) return bytes[0];
                    }
                }
            }
        } catch (ManagementException) { }
        catch (UnauthorizedAccessException) { }
        return null;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct DeviceProperty { public Guid Format; public uint Id; }
    [DllImport("bthprops.cpl")]
    private static extern uint BluetoothGetDeviceInfo(IntPtr radio, ref BluetoothDevice device);
    [DllImport("bthprops.cpl")] private static extern IntPtr BluetoothFindFirstRadio(ref int size, out IntPtr radio);
    [DllImport("bthprops.cpl")] private static extern bool BluetoothFindNextRadio(IntPtr search, out IntPtr radio);
    [DllImport("bthprops.cpl")] private static extern bool BluetoothFindRadioClose(IntPtr search);
    [DllImport("kernel32.dll")] private static extern bool CloseHandle(IntPtr handle);
    [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode, EntryPoint = "CM_Locate_DevNodeW")]
    private static extern uint CM_Locate_DevNode(out uint node, string instance, uint flags);
    [DllImport("cfgmgr32.dll", EntryPoint = "CM_Get_DevNode_PropertyW")]
    private static extern uint CM_Get_DevNode_Property(uint node, ref DeviceProperty key, out uint type, [Out] byte[] bytes, ref uint size, uint flags);
}
