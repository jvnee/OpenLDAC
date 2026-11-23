using System;
using System.Collections.Generic;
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
    private static readonly DeviceProperty WindowsBatteryLife = new DeviceProperty {
        Format = new Guid("49cd1f76-5626-4b17-a4e8-18b4aa1a2213"), Id = 10
    };
    private static readonly DeviceProperty BluetoothBatteryLife = new DeviceProperty {
        Format = new Guid("104ea319-6ee2-4701-bd47-8ddbf425bbe5"), Id = 2
    };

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
                if (connected) return new PeerStatus(true, readBattery ? BatteryFromWindows(id) : null);
            } while (BluetoothFindNextRadio(search, out radio));
        } finally { BluetoothFindRadioClose(search); }
        return new PeerStatus(false, null);
    }

    internal static int? BatteryFromWindows(string id, bool includeSavedDevices = false) {
        try {
            var nodes = new List<uint>();
            var containers = new HashSet<Guid>();
            string query = "SELECT PNPDeviceID FROM Win32_PnPEntity WHERE (PNPClass = 'Bluetooth' OR PNPClass = 'AudioEndpoint' OR PNPClass = 'Media')";
            if (!includeSavedDevices) query += " AND Present = TRUE";
            using (var search = new ManagementObjectSearcher(query))
            using (var devices = search.Get()) {
                foreach (ManagementObject device in devices) {
                    using (device) {
                        var instance = device["PNPDeviceID"] as string;
                        if (instance == null) continue;
                        uint node;
                        if (CM_Locate_DevNode(out node, instance, includeSavedDevices ? 1u : 0u) != 0) continue;
                        nodes.Add(node);
                        if (!instance.StartsWith(@"BTHENUM\DEV_" + id + @"\", StringComparison.OrdinalIgnoreCase)
                            && !instance.StartsWith(@"BTHLE\DEV_" + id + @"\", StringComparison.OrdinalIgnoreCase)) continue;
                        var value = NodeBattery(node);
                        if (value.HasValue) return value;
                        var container = Container(node);
                        if (container != Guid.Empty) containers.Add(container);
                    }
                }
            }
            foreach (var node in nodes) {
                if (!containers.Contains(Container(node))) continue;
                var value = NodeBattery(node);
                if (value.HasValue) return value;
            }
        } catch (ManagementException) { }
        catch (UnauthorizedAccessException) { }
        return null;
    }

    private static int? NodeBattery(uint node) {
        return NodeBattery(node, WindowsBatteryLife) ?? NodeBattery(node, BluetoothBatteryLife);
    }

    private static int? NodeBattery(uint node, DeviceProperty key) {
        var bytes = new byte[sizeof(uint)];
        uint size = (uint)bytes.Length, type;
        if (CM_Get_DevNode_Property(node, ref key, out type, bytes, ref size, 0) != 0) return null;
        if (type == 0x03 && size == 1 && bytes[0] <= 100) return bytes[0];
        if (type == 0x07 && size == 4 && BitConverter.ToUInt32(bytes, 0) <= 100) return bytes[0];
        return null;
    }

    private static Guid Container(uint node) {
        var key = new DeviceProperty { Format = new Guid("8c7ed206-3f8a-4827-b3ab-ae9e1faefc6c"), Id = 2 };
        var bytes = new byte[16];
        uint size = (uint)bytes.Length, type;
        return CM_Get_DevNode_Property(node, ref key, out type, bytes, ref size, 0) == 0 && type == 0x0d && size == 16
            ? new Guid(bytes) : Guid.Empty;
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
