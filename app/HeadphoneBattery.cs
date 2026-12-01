using System;
using System.Collections.Generic;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;

// Read Windows' existing reports. Never open HFP/SCO or change the audio route.
internal static class HeadphoneBattery {
    internal sealed class Node {
        internal string Instance;
        internal Guid Container;
        internal int? Level;
        internal bool Present;
    }

    internal static string Address(string identity) {
        if (identity == null) return null;
        if (Regex.IsMatch(identity, @"\A[0-9a-fA-F]{12}\z")) return identity.ToUpperInvariant();
        var match = Regex.Match(identity, @"(?i)(?:DEV_|&)([0-9a-f]{12})(?:\\|_C|$)");
        return match.Success ? match.Groups[1].Value.ToUpperInvariant() : null;
    }

    internal static int? Select(IEnumerable<Node> nodes, string identity, bool includeSaved) {
        string address = Address(identity);
        if (address == null) return null;
        var related = new HashSet<Guid>();
        int? level = null;
        foreach (var node in nodes) {
            if ((!includeSaved && !node.Present) || Address(node.Instance) != address) continue;
            if (node.Container != Guid.Empty) related.Add(node.Container);
            if (node.Level >= 0 && node.Level <= 100) level = Lower(level, node.Level);
        }
        foreach (var node in nodes) {
            if ((!includeSaved && !node.Present) || node.Container == Guid.Empty || !related.Contains(node.Container)) continue;
            if (node.Level >= 0 && node.Level <= 100) level = Lower(level, node.Level);
        }
        return level;
    }

    static int? Lower(int? a, int? b) { return !a.HasValue || b < a ? b : a; }

    internal static int? Decode(uint type, byte[] bytes, uint size) {
        if (bytes == null || size > bytes.Length) return null;
        if (type == 0x03 && size == 1 && bytes[0] <= 100) return bytes[0];
        if (type == 0x07 && size == 4) {
            uint value = BitConverter.ToUInt32(bytes, 0);
            if (value <= 100) return (int)value;
        }
        return null;
    }

    internal static int? Read(string identity, bool includeSaved = false) {
        if (Address(identity) == null) return null;
        // All device classes matter: Windows can put battery data on BTHHFENUM,
        // a BLE child or a sibling in the same physical device container.
        IntPtr set = SetupDiGetClassDevsW(IntPtr.Zero, null, IntPtr.Zero, includeSaved ? 4u : 6u);
        if (set == new IntPtr(-1)) return null;
        try {
            var nodes = new List<Node>();
            for (uint index = 0; index < 16384; index++) {
                var device = new Device { Size = (uint)Marshal.SizeOf(typeof(Device)) };
                if (!SetupDiEnumDeviceInfo(set, index, ref device)) break;
                var id = new StringBuilder(2048); uint needed;
                if (!SetupDiGetDeviceInstanceIdW(set, ref device, id, (uint)id.Capacity, out needed)) continue;
                string instance = id.ToString();
                if (!instance.StartsWith("BTH", StringComparison.OrdinalIgnoreCase) &&
                    !instance.StartsWith("SWD\\MMDEVAPI\\", StringComparison.OrdinalIgnoreCase)) continue;
                var container = new Key { Format = new Guid("8c7ed206-3f8a-4827-b3ab-ae9e1faefc6c"), Id = 2 };
                uint type, size = 16;
                var bytes = new byte[16];
                Guid group = CM_Get_DevNode_PropertyW(device.DevInst, ref container, out type, bytes, ref size, 0) == 0 && type == 0x0d && size == 16 ? new Guid(bytes) : Guid.Empty;
                // DIGCF_PRESENT restricts the normal read. Saved-device reads
                // explicitly opt into phantom nodes and are labelled by callers.
                nodes.Add(new Node { Instance = instance, Container = group, Present = !includeSaved,
                    Level = ReadLevel(device.DevInst, new Guid("104ea319-6ee2-4701-bd47-8ddbf425bbe5"), 2)
                        ?? ReadLevel(device.DevInst, new Guid("49cd1f76-5626-4b17-a4e8-18b4aa1a2213"), 10) });
            }
            return Select(nodes, identity, includeSaved);
        } finally { SetupDiDestroyDeviceInfoList(set); }
    }

    static int? ReadLevel(uint node, Guid format, uint id) {
        var key = new Key { Format = format, Id = id };
        var bytes = new byte[4]; uint type, size = 4;
        return CM_Get_DevNode_PropertyW(node, ref key, out type, bytes, ref size, 0) == 0 ? Decode(type, bytes, size) : null;
    }

    internal static bool Connected(string identity) {
        string address = Address(identity);
        if (address == null) return false;
        int size = 4; IntPtr radio;
        IntPtr search = BluetoothFindFirstRadio(ref size, out radio);
        if (search == IntPtr.Zero) return false;
        try {
            do {
                var device = new BluetoothDevice { Size = Marshal.SizeOf(typeof(BluetoothDevice)), Address = ulong.Parse(address, NumberStyles.HexNumber, CultureInfo.InvariantCulture) };
                try { if (BluetoothGetDeviceInfo(radio, ref device) == 0 && device.Connected != 0) return true; }
                finally { CloseHandle(radio); }
            } while (BluetoothFindNextRadio(search, out radio));
        } finally { BluetoothFindRadioClose(search); }
        return false;
    }

    [StructLayout(LayoutKind.Sequential)] struct Device { internal uint Size; internal Guid Class; internal uint DevInst; internal IntPtr Reserved; }
    [StructLayout(LayoutKind.Sequential)] struct Key { internal Guid Format; internal uint Id; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct BluetoothDevice {
        internal int Size; internal ulong Address; internal uint Class;
        internal int Connected, Remembered, Authenticated;
        [MarshalAs(UnmanagedType.ByValArray, SizeConst = 8)] internal ushort[] LastSeen;
        [MarshalAs(UnmanagedType.ByValArray, SizeConst = 8)] internal ushort[] LastUsed;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 248)] internal string Name;
    }
    [DllImport("setupapi.dll", CharSet = CharSet.Unicode)] static extern IntPtr SetupDiGetClassDevsW(IntPtr type, string enumerator, IntPtr parent, uint flags);
    [DllImport("setupapi.dll")] static extern bool SetupDiEnumDeviceInfo(IntPtr set, uint index, ref Device device);
    [DllImport("setupapi.dll", CharSet = CharSet.Unicode)] static extern bool SetupDiGetDeviceInstanceIdW(IntPtr set, ref Device device, StringBuilder id, uint size, out uint needed);
    [DllImport("setupapi.dll")] static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);
    [DllImport("cfgmgr32.dll")] static extern uint CM_Get_DevNode_PropertyW(uint node, ref Key key, out uint type, [Out] byte[] bytes, ref uint size, uint flags);
    [DllImport("bthprops.cpl")] static extern IntPtr BluetoothFindFirstRadio(ref int size, out IntPtr radio);
    [DllImport("bthprops.cpl")] static extern bool BluetoothFindNextRadio(IntPtr search, out IntPtr radio);
    [DllImport("bthprops.cpl")] static extern bool BluetoothFindRadioClose(IntPtr search);
    [DllImport("bthprops.cpl")] static extern uint BluetoothGetDeviceInfo(IntPtr radio, ref BluetoothDevice device);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
}
