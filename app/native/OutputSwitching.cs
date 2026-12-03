using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

internal sealed class AudioOutput {
    public string Id { get; set; }
    public string Name { get; set; }
    public override string ToString() { return Name; }
}
internal sealed class AudioDefaults {
    internal readonly string Console, Multimedia;
    internal AudioDefaults(string console, string multimedia) { Console=console; Multimedia=multimedia; }
    internal bool Matches(AudioDefaults other) { return other!=null && Console==other.Console && Multimedia==other.Multimedia; }
    internal bool Is(string id) { return !String.IsNullOrEmpty(id) && Console==id && Multimedia==id; }
}
internal interface IAudioOutputAccess {
    AudioDefaults ReadDefaults();
    bool TrySetDefaults(AudioDefaults expected, AudioDefaults desired);
}

// Own only changes made after explicit opt-in. A manual switch suspends us until
// the next disconnect, so polling cannot steal the user's selected output.
internal sealed class OutputSwitching {
    readonly IAudioOutputAccess audio;
    bool wasReady, manualHold;
    string owned;
    internal string Status { get; private set; }
    internal bool HasOwnership { get { return owned!=null; } }
    internal void DisabledWithoutOwnership(){if(owned==null){wasReady=false;manualHold=false;Status="Automatic output switching is off.";}}
    internal OutputSwitching(IAudioOutputAccess audio) { this.audio=audio; }
    internal void Observe(bool enabled, bool ready, string nativeId, string fallbackId) {
        var current=audio.ReadDefaults();
        if(owned!=null && !current.Is(owned)) { owned=null; manualHold=true; }
        if(!enabled || !ready) {
            if(owned!=null) {
                if(String.IsNullOrEmpty(fallbackId) || fallbackId==owned || !audio.TrySetDefaults(current,new AudioDefaults(fallbackId,fallbackId))) {
                    Status="Waiting for the fallback output.";return;
                }
                owned=null;
            }
            wasReady=false;manualHold=false;
            Status=enabled ? "Waiting for the headphones." : "Automatic output switching is off.";
            return;
        }
        if(manualHold) { wasReady=true;Status="Keeping your manually selected output until the headphones disconnect.";return; }
        if(owned!=null) { Status="Using the serein audio output.";return; }
        if(wasReady)return;
        if(String.IsNullOrEmpty(nativeId) || String.IsNullOrEmpty(fallbackId) || nativeId==fallbackId) {
            Status="Choose a different fallback output first.";return;
        }
        if(current.Is(nativeId) || audio.TrySetDefaults(current,new AudioDefaults(nativeId,nativeId))) {
            owned=nativeId;wasReady=true;Status="Using the serein audio output.";
        } else if(!audio.ReadDefaults().Matches(current)) {
            manualHold=true;wasReady=true;
            Status="Keeping your manually selected output until the headphones disconnect.";
        } else Status="The output is unavailable. Waiting to retry.";
    }
}

// Per-user Core Audio operations. Never changes per-app routes, communications
// output, device volume, driver settings, or microphone selection.
internal sealed class WindowsAudioOutputs : IAudioOutputAccess {
    static readonly Guid EnumeratorClass=new Guid("BCDE0395-E52F-467C-8E3D-C4579291692E");
    static readonly Guid PolicyClass=new Guid("870AF99C-171D-4F9E-AF0D-E63DF40C2BC9");
    static readonly PropertyKey FriendlyName=new PropertyKey(new Guid("A45C254E-DF1C-4EFD-8020-67D146A850E0"),14);
    internal static IList<AudioOutput> List() {
        var results=new List<AudioOutput>();IMMDeviceEnumerator enumerator=null;IMMDeviceCollection devices=null;
        try {
            enumerator=(IMMDeviceEnumerator)Activator.CreateInstance(Type.GetTypeFromCLSID(EnumeratorClass));
            Marshal.ThrowExceptionForHR(enumerator.EnumAudioEndpoints(0,1,out devices));uint count;Marshal.ThrowExceptionForHR(devices.GetCount(out count));
            if(count>512)throw new InvalidOperationException("Too many audio outputs.");
            for(uint index=0;index<count;index++) {
                IMMDevice device=null;IPropertyStore properties=null;PropVariant name=new PropVariant();
                try {
                    Marshal.ThrowExceptionForHR(devices.Item(index,out device));string id;Marshal.ThrowExceptionForHR(device.GetId(out id));
                    Marshal.ThrowExceptionForHR(device.OpenPropertyStore(0,out properties));var key=FriendlyName;
                    Marshal.ThrowExceptionForHR(properties.GetValue(ref key,out name));
                    string label=name.Type==31 ? Marshal.PtrToStringUni(name.Pointer) : null;
                    if(ValidId(id) && !String.IsNullOrWhiteSpace(label))results.Add(new AudioOutput {Id=id,Name=label});
                }finally{PropVariantClear(ref name);Release(properties);Release(device);}
            }
            return results;
        }finally{Release(devices);Release(enumerator);}
    }
    public AudioDefaults ReadDefaults() {
        IMMDeviceEnumerator enumerator=null;
        try {
            enumerator=(IMMDeviceEnumerator)Activator.CreateInstance(Type.GetTypeFromCLSID(EnumeratorClass));
            return new AudioDefaults(DefaultId(enumerator,0),DefaultId(enumerator,1));
        }finally{Release(enumerator);}
    }
    public bool TrySetDefaults(AudioDefaults expected, AudioDefaults desired) {
        if(expected==null || desired==null || !ValidId(desired.Console) || !ValidId(desired.Multimedia))return false;
        var available=List();bool console=false,multimedia=false;
        foreach(var output in available){console|=output.Id==desired.Console;multimedia|=output.Id==desired.Multimedia;}
        if(!console || !multimedia || !ReadDefaults().Matches(expected))return false;
        IPolicyConfig policy=null;bool changedConsole=false;
        try {
            policy=(IPolicyConfig)Activator.CreateInstance(Type.GetTypeFromCLSID(PolicyClass));
            Marshal.ThrowExceptionForHR(policy.SetDefaultEndpoint(desired.Console,0));changedConsole=true;
            // Do not overwrite a multimedia selection made since the first call.
            if(ReadDefaults().Multimedia!=expected.Multimedia)throw new InvalidOperationException("Audio output changed.");
            Marshal.ThrowExceptionForHR(policy.SetDefaultEndpoint(desired.Multimedia,1));return true;
        }catch(COMException){return Rollback(policy,changedConsole,expected,desired);}
        catch(InvalidOperationException){return Rollback(policy,changedConsole,expected,desired);}
        finally{Release(policy);}
    }
    bool Rollback(IPolicyConfig policy,bool changed,AudioDefaults previous,AudioDefaults attempted) {
        try {if(changed && ValidId(previous.Console) && ReadDefaults().Console==attempted.Console)policy.SetDefaultEndpoint(previous.Console,0);}catch(COMException){}
        return false;
    }
    internal static bool ValidId(string value) {
        if(String.IsNullOrEmpty(value) || value.Length>1024)return false;
        foreach(char c in value)if(Char.IsControl(c))return false;
        return true;
    }
    static string DefaultId(IMMDeviceEnumerator enumerator,int role) {
        IMMDevice device=null;
        try {int status=enumerator.GetDefaultAudioEndpoint(0,role,out device);if(status<0)return null;string id;Marshal.ThrowExceptionForHR(device.GetId(out id));return id;}
        finally{Release(device);}
    }
    static void Release(object value){if(value!=null && Marshal.IsComObject(value))Marshal.ReleaseComObject(value);}
    [DllImport("ole32.dll")]static extern int PropVariantClear(ref PropVariant value);
    [StructLayout(LayoutKind.Sequential)]struct PropertyKey {
        internal Guid Format;internal uint Id;internal PropertyKey(Guid format,uint id){Format=format;Id=id;}
    }
    [StructLayout(LayoutKind.Explicit,Size=24)]struct PropVariant {
        [FieldOffset(0)]internal ushort Type;[FieldOffset(8)]internal IntPtr Pointer;
    }
    [ComImport,Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]interface IMMDeviceEnumerator {
        [PreserveSig]int EnumAudioEndpoints(int flow,uint state,out IMMDeviceCollection devices);
        [PreserveSig]int GetDefaultAudioEndpoint(int flow,int role,out IMMDevice device);
        [PreserveSig]int GetDevice([MarshalAs(UnmanagedType.LPWStr)]string id,out IMMDevice device);
        [PreserveSig]int RegisterEndpointNotificationCallback(IntPtr client);
        [PreserveSig]int UnregisterEndpointNotificationCallback(IntPtr client);
    }
    [ComImport,Guid("0BD7A1BE-7A1A-44DB-8397-C0A0E3360B47"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]interface IMMDeviceCollection {
        [PreserveSig]int GetCount(out uint count);[PreserveSig]int Item(uint index,out IMMDevice device);
    }
    [ComImport,Guid("D666063F-1587-4E43-81F1-B948E807363F"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]interface IMMDevice {
        [PreserveSig]int Activate(ref Guid iid,uint context,IntPtr parameters,[MarshalAs(UnmanagedType.IUnknown)]out object value);
        [PreserveSig]int OpenPropertyStore(uint mode,out IPropertyStore properties);
        [PreserveSig]int GetId([MarshalAs(UnmanagedType.LPWStr)]out string id);
        [PreserveSig]int GetState(out uint state);
    }
    [ComImport,Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]interface IPropertyStore {
        [PreserveSig]int GetCount(out uint count);[PreserveSig]int GetAt(uint index,out PropertyKey key);
        [PreserveSig]int GetValue(ref PropertyKey key,out PropVariant value);
        [PreserveSig]int SetValue(ref PropertyKey key,ref PropVariant value);[PreserveSig]int Commit();
    }
    // IPolicyConfig is version-specific. Activation or unsupported operations
    // fail without changing the remaining roles; the caller reports the failure.
    [ComImport,Guid("F8679F50-850A-41CF-9C72-430F290290C8"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]interface IPolicyConfig {
        [PreserveSig]int GetMixFormat(IntPtr id,IntPtr format);
        [PreserveSig]int GetDeviceFormat(IntPtr id,int defaults,IntPtr format);
        [PreserveSig]int ResetDeviceFormat(IntPtr id);
        [PreserveSig]int SetDeviceFormat(IntPtr id,IntPtr endpoint,IntPtr mix);
        [PreserveSig]int GetProcessingPeriod(IntPtr id,int defaults,IntPtr period,IntPtr minimum);
        [PreserveSig]int SetProcessingPeriod(IntPtr id,IntPtr period);
        [PreserveSig]int GetShareMode(IntPtr id,IntPtr mode);
        [PreserveSig]int SetShareMode(IntPtr id,IntPtr mode);
        [PreserveSig]int GetPropertyValue(IntPtr id,IntPtr key,IntPtr value);
        [PreserveSig]int SetPropertyValue(IntPtr id,IntPtr key,IntPtr value);
        [PreserveSig]int SetDefaultEndpoint([MarshalAs(UnmanagedType.LPWStr)]string id,int role);
        [PreserveSig]int SetEndpointVisibility(IntPtr id,int visible);
    }
}
