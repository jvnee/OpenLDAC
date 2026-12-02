using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;
using System.Collections.Generic;
using System.IO;
using System.Text.RegularExpressions;

// SetupAPI keeps the preview installer independent of WDK utilities.
public static class OpenLdacDeviceSetup {
    public sealed class Headset {
        public string Instance { get; set; }
        public string Name { get; set; }
        public string Adapter { get; set; }
        public string AdapterHardwareId { get; set; }
        public override string ToString() { return Name; }
    }
    const string SinkPrefix = "BTHENUM\\{0000110B-0000-1000-8000-00805F9B34FB}";
    [StructLayout(LayoutKind.Sequential)]
    struct Device { public uint Size; public Guid Class; public uint DevInst; public IntPtr Reserved; }
    [StructLayout(LayoutKind.Sequential)]
    struct RemoveParams { public uint HeaderSize,Action,Scope,HardwareProfile; }
    [StructLayout(LayoutKind.Sequential)]
    struct CodeIntegrity { public uint Length, Options; }
    [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)]
    struct BluetoothDevice {
        public int Size; public ulong Address; public uint Class;
        public int Connected,Remembered,Authenticated;
        [MarshalAs(UnmanagedType.ByValArray,SizeConst=8)] public ushort[] LastSeen;
        [MarshalAs(UnmanagedType.ByValArray,SizeConst=8)] public ushort[] LastUsed;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=248)] public string Name;
    }
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct InstallParams {
        public int Size; public uint Flags, FlagsEx;
        public IntPtr Parent, Callback, Context, Queue, Reserved; public uint Reserved2;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=260)] public string Path;
    }
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct Driver {
        public int Size; public uint Type; public IntPtr Reserved;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=256)] public string Description;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=256)] public string Manufacturer;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=256)] public string Provider;
        public System.Runtime.InteropServices.ComTypes.FILETIME Date; public ulong Version;
    }
    [DllImport("ntdll.dll")] static extern int NtQuerySystemInformation(int kind, ref CodeIntegrity value, int size, out int returned);
    [DllImport("setupapi.dll", SetLastError=true)] static extern IntPtr SetupDiCreateDeviceInfoList(ref Guid type, IntPtr parent);
    [DllImport("setupapi.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool SetupDiCreateDeviceInfoW(IntPtr set, string name, ref Guid type, string description, IntPtr parent, uint flags, ref Device device);
    [DllImport("setupapi.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool SetupDiOpenDeviceInfoW(IntPtr set, string id, IntPtr parent, uint flags, ref Device device);
    [DllImport("setupapi.dll", SetLastError=true)] static extern bool SetupDiSetDeviceRegistryPropertyW(IntPtr set, ref Device device, uint property, byte[] data, uint length);
    [DllImport("setupapi.dll", SetLastError=true)] static extern bool SetupDiCallClassInstaller(uint action, IntPtr set, ref Device device);
    [DllImport("setupapi.dll", SetLastError=true)] static extern bool SetupDiSetClassInstallParamsW(IntPtr set, ref Device device, ref RemoveParams parameters, uint size);
    [DllImport("setupapi.dll")] static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);
    [DllImport("newdev.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool UpdateDriverForPlugAndPlayDevicesW(IntPtr parent, string hardwareId, string inf, uint flags, out bool reboot);
    [DllImport("setupapi.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr SetupDiGetClassDevsW(IntPtr type, string enumerator, IntPtr parent, uint flags);
    [DllImport("setupapi.dll", SetLastError=true)] static extern bool SetupDiEnumDeviceInfo(IntPtr set, uint index, ref Device device);
    [DllImport("setupapi.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool SetupDiGetDeviceInstanceIdW(IntPtr set, ref Device device, StringBuilder id, uint size, out uint needed);
    [DllImport("setupapi.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool SetupDiGetDeviceRegistryPropertyW(IntPtr set, ref Device device, uint property, out uint type, byte[] data, uint size, out uint needed);
    [DllImport("setupapi.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool SetupDiGetDeviceInstallParamsW(IntPtr set, ref Device device, ref InstallParams parameters);
    [DllImport("setupapi.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool SetupDiSetDeviceInstallParamsW(IntPtr set, ref Device device, ref InstallParams parameters);
    [DllImport("setupapi.dll", SetLastError=true)] static extern bool SetupDiBuildDriverInfoList(IntPtr set, ref Device device, uint type);
    [DllImport("setupapi.dll", SetLastError=true)] static extern bool SetupDiDestroyDriverInfoList(IntPtr set, ref Device device, uint type);
    [DllImport("setupapi.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool SetupDiEnumDriverInfoW(IntPtr set, ref Device device, uint type, uint index, ref Driver driver);
    [DllImport("newdev.dll", SetLastError=true)] static extern bool DiInstallDevice(IntPtr parent, IntPtr set, ref Device device, ref Driver driver, uint flags, out bool reboot);
    [DllImport("cfgmgr32.dll")] static extern uint CM_Get_Parent(out uint parent, uint child, uint flags);
    [DllImport("cfgmgr32.dll",CharSet=CharSet.Unicode)] static extern uint CM_Get_Device_IDW(uint node, StringBuilder id, uint size, uint flags);
    [DllImport("bthprops.cpl")] static extern IntPtr BluetoothFindFirstRadio(ref int size,out IntPtr radio);
    [DllImport("bthprops.cpl")] static extern bool BluetoothFindNextRadio(IntPtr search,out IntPtr radio);
    [DllImport("bthprops.cpl")] static extern bool BluetoothFindRadioClose(IntPtr search);
    [DllImport("bthprops.cpl")] static extern uint BluetoothGetDeviceInfo(IntPtr radio,ref BluetoothDevice device);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    static Guid Media = new Guid("4D36E96C-E325-11CE-BFC1-08002BE10318");
    static void Check(bool result, string action) { if (!result) throw new Win32Exception(Marshal.GetLastWin32Error(), action); }
    static IntPtr CreateSet() {
        IntPtr set = SetupDiCreateDeviceInfoList(ref Media, IntPtr.Zero);
        if (set == new IntPtr(-1)) throw new Win32Exception(Marshal.GetLastWin32Error());
        return set;
    }
    public static bool TestSigningEnabled() {
        var value = new CodeIntegrity { Length = 8 }; int returned;
        int result = NtQuerySystemInformation(103, ref value, 8, out returned);
        if (result < 0 || returned < 8) throw new InvalidOperationException("Cannot read Windows code-integrity settings.");
        return (value.Options & 2) != 0;
    }
    public static string CreateRender() {
        IntPtr set = CreateSet();
        try {
            var device = new Device { Size = (uint)Marshal.SizeOf(typeof(Device)) };
            Check(SetupDiCreateDeviceInfoW(set, "OpenLDACRENDER", ref Media, "OpenLDAC Audio", IntPtr.Zero, 1, ref device), "Create the OpenLDAC audio device");
            byte[] id = Encoding.Unicode.GetBytes("ROOT\\OPENLDACRENDER\0\0");
            Check(SetupDiSetDeviceRegistryPropertyW(set, ref device, 1, id, (uint)id.Length), "Set the OpenLDAC hardware ID");
            Check(SetupDiCallClassInstaller(0x19, set, ref device), "Register the OpenLDAC audio device");
            return "ROOT\\OPENLDACRENDER";
        } finally { SetupDiDestroyDeviceInfoList(set); }
    }
    public static void RemoveRender(string instance) {
        if (!Regex.IsMatch(instance,@"^ROOT\\(?:OPENLDACRENDER|MEDIA)\\[A-Z0-9&]+$",RegexOptions.IgnoreCase)) throw new ArgumentException("Expected the OpenLDAC root device.");
        IntPtr set = CreateSet();
        try {
            var device = new Device { Size = (uint)Marshal.SizeOf(typeof(Device)) };
            Check(SetupDiOpenDeviceInfoW(set, instance, IntPtr.Zero, 0, ref device), "Open the OpenLDAC audio device");
            string hardware=Property(set,ref device,1);
            if(!string.Equals(hardware,"ROOT\\OPENLDACRENDER",StringComparison.OrdinalIgnoreCase)) throw new InvalidOperationException("This device is not an OpenLDAC output.");
            var remove=new RemoveParams{HeaderSize=8,Action=5,Scope=1};
            Check(SetupDiSetClassInstallParamsW(set,ref device,ref remove,(uint)Marshal.SizeOf(typeof(RemoveParams))),"Prepare OpenLDAC audio removal");
            Check(SetupDiCallClassInstaller(5, set, ref device), "Remove the OpenLDAC audio device");
        } finally { SetupDiDestroyDeviceInfoList(set); }
    }
    public static bool Bind(string hardwareId, string inf) {
        if(hardwareId!="ROOT\\OPENLDACRENDER") throw new ArgumentException("Only the OpenLDAC root output can be installed by hardware ID.");
        bool reboot;
        Check(UpdateDriverForPlugAndPlayDevicesW(IntPtr.Zero, hardwareId, inf, 1, out reboot), "Install the selected audio driver");
        return reboot;
    }
    static string Property(IntPtr set, ref Device device, uint property) {
        var bytes=new byte[8192]; uint type,needed;
        return SetupDiGetDeviceRegistryPropertyW(set,ref device,property,out type,bytes,(uint)bytes.Length,out needed) ? Encoding.Unicode.GetString(bytes,0,(int)Math.Min(needed,(uint)bytes.Length)).Split('\0')[0] : "";
    }
    public static Headset[] Headsets(bool presentOnly = true) {
        var result=new List<Headset>(); IntPtr set=SetupDiGetClassDevsW(IntPtr.Zero,"BTHENUM",IntPtr.Zero,presentOnly ? 6u : 4u);
        if(set==new IntPtr(-1)) throw new Win32Exception(Marshal.GetLastWin32Error());
        try {
            for(uint index=0;;index++) {
                var device=new Device{Size=(uint)Marshal.SizeOf(typeof(Device))};
                if(!SetupDiEnumDeviceInfo(set,index,ref device)) { if(Marshal.GetLastWin32Error()==259) break; throw new Win32Exception(Marshal.GetLastWin32Error()); }
                var id=new StringBuilder(1024); uint needed;
                Check(SetupDiGetDeviceInstanceIdW(set,ref device,id,(uint)id.Capacity,out needed),"Read Bluetooth audio identity");
                if(!id.ToString().StartsWith(SinkPrefix,StringComparison.OrdinalIgnoreCase)) continue;
                string name=Property(set,ref device,12); if(name.Length==0) name=Property(set,ref device,0);
                string adapter="Windows Bluetooth", adapterHardwareId=""; uint node=device.DevInst;
                // Walk only this audio child's parent chain; never choose an unrelated radio.
                for(int depth=0;depth<12;depth++) {
                    uint parent; if(CM_Get_Parent(out parent,node,0)!=0) break; node=parent;
                    var parentId=new StringBuilder(1024); if(CM_Get_Device_IDW(node,parentId,(uint)parentId.Capacity,0)!=0) break;
                    if(parentId.ToString().StartsWith("BTHENUM\\DEV_",StringComparison.OrdinalIgnoreCase)) {
                        using(var key=Microsoft.Win32.Registry.LocalMachine.OpenSubKey("SYSTEM\\CurrentControlSet\\Enum\\"+parentId)) {
                            if(key!=null) { string pairedName=Convert.ToString(key.GetValue("FriendlyName")); if(pairedName.Length>0) name=pairedName; }
                        }
                    }
                    if(parentId.ToString().StartsWith("USB\\VID_",StringComparison.OrdinalIgnoreCase)) {
                        var hardware = Regex.Match(parentId.ToString(), @"^USB\\VID_([0-9A-F]{4})&PID_([0-9A-F]{4})", RegexOptions.IgnoreCase);
                        if (hardware.Success) adapterHardwareId = hardware.Groups[1].Value.ToUpperInvariant() + ":" + hardware.Groups[2].Value.ToUpperInvariant();
                        using(var key=Microsoft.Win32.Registry.LocalMachine.OpenSubKey("SYSTEM\\CurrentControlSet\\Enum\\"+parentId)) {
                            if(key!=null) { string label=Convert.ToString(key.GetValue("FriendlyName")??key.GetValue("DeviceDesc")); int separator=label.LastIndexOf(';'); adapter=separator>=0?label.Substring(separator+1):label; }
                        }
                        break;
                    }
                }
                string paired=PairedName(id.ToString()); if(paired.Length>0) name=paired;
                result.Add(new Headset{Instance=id.ToString(),Name=name.Length==0?"Bluetooth audio device":name,Adapter=adapter,AdapterHardwareId=adapterHardwareId});
            }
        } finally { SetupDiDestroyDeviceInfoList(set); }
        return result.ToArray();
    }

    public static Headset BoundHeadset() {
        foreach (var headset in Headsets(false)) {
            using (var key = Microsoft.Win32.Registry.LocalMachine.OpenSubKey("SYSTEM\\CurrentControlSet\\Enum\\" + headset.Instance)) {
                if (key != null && string.Equals(Convert.ToString(key.GetValue("Service")), "OpenLdacProfileProbe", StringComparison.OrdinalIgnoreCase)) return headset;
            }
        }
        return null;
    }

    public static bool HasRenderOutput() {
        IntPtr set = SetupDiGetClassDevsW(IntPtr.Zero, "ROOT", IntPtr.Zero, 4);
        if (set == new IntPtr(-1)) throw new Win32Exception(Marshal.GetLastWin32Error());
        try {
            for (uint index = 0; ; index++) {
                var device = new Device { Size = (uint)Marshal.SizeOf(typeof(Device)) };
                if (!SetupDiEnumDeviceInfo(set, index, ref device)) {
                    if (Marshal.GetLastWin32Error() == 259) return false;
                    throw new Win32Exception(Marshal.GetLastWin32Error());
                }
                if (string.Equals(Property(set, ref device, 1), "ROOT\\OPENLDACRENDER", StringComparison.OrdinalIgnoreCase)) return true;
            }
        } finally { SetupDiDestroyDeviceInfoList(set); }
    }
    static string PairedName(string instance) {
        var match=Regex.Match(instance,@"&([0-9A-F]{12})_C",RegexOptions.IgnoreCase);
        if(!match.Success) return "";
        ulong address=Convert.ToUInt64(match.Groups[1].Value,16); int size=4; IntPtr radio;
        IntPtr search=BluetoothFindFirstRadio(ref size,out radio); if(search==IntPtr.Zero) return "";
        try {
            do {
                var device=new BluetoothDevice{Size=Marshal.SizeOf(typeof(BluetoothDevice)),Address=address};
                try { if(BluetoothGetDeviceInfo(radio,ref device)==0 && !string.IsNullOrEmpty(device.Name)) return device.Name; }
                finally { CloseHandle(radio); }
            } while(BluetoothFindNextRadio(search,out radio));
        } finally { BluetoothFindRadioClose(search); }
        return "";
    }
    public static string InspectHeadsetDriver(string instance,string inf) {
        string description; SelectHeadsetDriver(instance,inf,false,out description); return description;
    }
    public static bool BindHeadset(string instance,string inf) {
        string description; return SelectHeadsetDriver(instance,inf,true,out description);
    }
    static bool SelectHeadsetDriver(string instance,string inf,bool apply,out string description) {
        description="";
        bool present=false; foreach(var headset in Headsets(false)) if(string.Equals(headset.Instance,instance,StringComparison.OrdinalIgnoreCase)) present=true;
        if(!present) throw new ArgumentException("Select a currently paired Bluetooth audio device.");
        if(!Path.IsPathRooted(inf)||!File.Exists(inf)) throw new ArgumentException("The driver INF is missing.");
        IntPtr set=CreateSet(); bool built=false;
        try {
            var device=new Device{Size=(uint)Marshal.SizeOf(typeof(Device))};
            Check(SetupDiOpenDeviceInfoW(set,instance,IntPtr.Zero,0,ref device),"Open the selected headset");
            var parameters=new InstallParams{Size=Marshal.SizeOf(typeof(InstallParams))};
            Check(SetupDiGetDeviceInstallParamsW(set,ref device,ref parameters),"Read headset installation settings");
            parameters.Flags|=0x10000; parameters.FlagsEx|=0x800; parameters.Path=inf;
            Check(SetupDiSetDeviceInstallParamsW(set,ref device,ref parameters),"Select the packaged audio driver");
            Check(SetupDiBuildDriverInfoList(set,ref device,2),"Read compatible models in the selected INF"); built=true;
            var driver=new Driver{Size=Marshal.SizeOf(typeof(Driver))};
            Check(SetupDiEnumDriverInfoW(set,ref device,2,0,ref driver),"Find a compatible audio driver model");
            description=driver.Description;
            if(!apply) return false;
            bool reboot; Check(DiInstallDevice(IntPtr.Zero,set,ref device,ref driver,2,out reboot),"Install the driver on the selected headset"); return reboot;
        } finally { if(built) { var device=new Device{Size=(uint)Marshal.SizeOf(typeof(Device))}; if(SetupDiOpenDeviceInfoW(set,instance,IntPtr.Zero,0,ref device)) SetupDiDestroyDriverInfoList(set,ref device,2); } SetupDiDestroyDeviceInfoList(set); }
    }
}
