using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

public static class BarrotBinding {
    [StructLayout(LayoutKind.Sequential)]
    struct Device { public int Size; public Guid Class; public uint Node; public IntPtr Reserved; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct InstallParams {
        public int Size;
        public uint Flags, FlagsEx;
        public IntPtr Parent, Callback, Context, Queue, Reserved;
        public uint Reserved2;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string Path;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Driver {
        public int Size;
        public uint Type;
        public IntPtr Reserved;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string Description;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string Manufacturer;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string Provider;
        public System.Runtime.InteropServices.ComTypes.FILETIME Date;
        public ulong Version;
    }

    [DllImport("setupapi.dll", SetLastError = true)]
    static extern IntPtr SetupDiCreateDeviceInfoList(IntPtr guid, IntPtr parent);
    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool SetupDiOpenDeviceInfoW(IntPtr set, string instance, IntPtr parent, uint flags, ref Device device);
    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool SetupDiGetDeviceInstallParamsW(IntPtr set, ref Device device, ref InstallParams parameters);
    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool SetupDiSetDeviceInstallParamsW(IntPtr set, ref Device device, ref InstallParams parameters);
    [DllImport("setupapi.dll", SetLastError = true)]
    static extern bool SetupDiBuildDriverInfoList(IntPtr set, ref Device device, uint type);
    [DllImport("setupapi.dll", SetLastError = true)]
    static extern bool SetupDiDestroyDriverInfoList(IntPtr set, ref Device device, uint type);
    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool SetupDiEnumDriverInfoW(IntPtr set, ref Device device, uint type, uint index, ref Driver driver);
    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool SetupDiSetSelectedDriverW(IntPtr set, ref Device device, ref Driver driver);
    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool SetupDiSetDeviceRegistryPropertyW(IntPtr set, ref Device device, uint property, byte[] data, uint length);
    [DllImport("setupapi.dll", SetLastError = true)]
    static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);
    [DllImport("newdev.dll", SetLastError = true)]
    static extern bool DiInstallDevice(IntPtr parent, IntPtr set, ref Device device, ref Driver driver, uint flags, out bool restart);

    static void Check(bool ok, string operation) {
        if (!ok) throw new InvalidOperationException(operation, new Win32Exception(Marshal.GetLastWin32Error()));
    }

    public static string Select(string instance, string inf, string description, Guid targetClass, bool apply) {
        var set = SetupDiCreateDeviceInfoList(IntPtr.Zero, IntPtr.Zero);
        Check(set != new IntPtr(-1), "Create device information set");
        var device = new Device { Size = Marshal.SizeOf(typeof(Device)) };
        Guid originalClass = Guid.Empty;
        bool changedClass = false, installed = false;
        try {
            Check(SetupDiOpenDeviceInfoW(set, instance, IntPtr.Zero, 0, ref device), "Open USB Bluetooth device instance");
            originalClass = device.Class;
            var driver = Find(set, ref device, inf, description);
            if (!driver.HasValue && device.Class != targetClass && apply) {
                Check(SetClass(set, ref device, targetClass), "Set driver setup class");
                changedClass = true;
                device.Class = targetClass;
                driver = Find(set, ref device, inf, description);
            }
            if (!driver.HasValue) return null;
            var selected = driver.Value;
            if (!apply) return selected.Description + " [" + selected.Provider + "]";
            Check(SetupDiSetSelectedDriverW(set, ref device, ref selected), "Select driver model");
            bool restart;
            Check(DiInstallDevice(IntPtr.Zero, set, ref device, ref selected, 2, out restart), "Install selected driver model");
            installed = true;
            return selected.Description + " [" + selected.Provider + "] restart=" + restart;
        } finally {
            if (changedClass && !installed) SetClass(set, ref device, originalClass);
            SetupDiDestroyDeviceInfoList(set);
        }
    }

    static bool SetClass(IntPtr set, ref Device device, Guid value) {
        byte[] clsid = Encoding.Unicode.GetBytes(value.ToString("B") + "\0");
        return SetupDiSetDeviceRegistryPropertyW(set, ref device, 8, clsid, (uint)clsid.Length);
    }

    static Driver? Find(IntPtr set, ref Device device, string inf, string description) {
        var parameters = new InstallParams { Size = Marshal.SizeOf(typeof(InstallParams)) };
        Check(SetupDiGetDeviceInstallParamsW(set, ref device, ref parameters), "Get driver selection parameters");
        parameters.Flags |= 0x10000; // DI_ENUMSINGLEINF
        parameters.FlagsEx |= 0x800; // DI_FLAGSEX_ALLOWEXCLUDEDDRVS
        parameters.Path = inf;
        Check(SetupDiSetDeviceInstallParamsW(set, ref device, ref parameters), "Select exact INF path");
        Check(SetupDiBuildDriverInfoList(set, ref device, 1), "Read signed INF driver models");
        for (uint index = 0; ; index++) {
            var driver = new Driver { Size = Marshal.SizeOf(typeof(Driver)) };
            if (!SetupDiEnumDriverInfoW(set, ref device, 1, index, ref driver)) {
                int error = Marshal.GetLastWin32Error();
                if (error == 259) {
                    Check(SetupDiDestroyDriverInfoList(set, ref device, 1), "Release driver model list");
                    return null;
                }
                throw new Win32Exception(error);
            }
            if (string.Equals(driver.Description, description, StringComparison.OrdinalIgnoreCase)) return driver;
        }
    }
}
