using System;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Threading;
using System.Windows;
using System.Windows.Interop;

// One desktop helper per signed-in user/session. Opening setup again activates
// that helper instead of starting a second output switcher or shortcut owner.
internal sealed class DesktopActivation : IDisposable {
    readonly Mutex mutex;readonly bool owner;HwndSource source;Action activate;
    static readonly uint Message=RegisterWindowMessage("serein.desktop.activate.v1");
    internal bool Existing { get { return !owner; } }
    internal DesktopActivation(){
        string user=WindowsIdentity.GetCurrent().User.Value;
        mutex=new Mutex(false,@"Local\serein.Desktop."+user);
        try{owner=mutex.WaitOne(0,false);}catch(AbandonedMutexException){owner=true;}
    }
    internal void Notify(){if(Message!=0)PostMessage(new IntPtr(0xffff),Message,IntPtr.Zero,IntPtr.Zero);}
    internal void Attach(Window window,Action show){
        activate=show;IntPtr handle=new WindowInteropHelper(window).EnsureHandle();source=HwndSource.FromHwnd(handle);source.AddHook(Hook);
    }
    IntPtr Hook(IntPtr handle,int message,IntPtr wParam,IntPtr lParam,ref bool handled){
        if((uint)message==Message && activate!=null){handled=true;activate();}return IntPtr.Zero;
    }
    public void Dispose(){activate=null;if(source!=null){if(!source.IsDisposed)source.RemoveHook(Hook);source=null;}if(owner)mutex.ReleaseMutex();mutex.Dispose();}
    [DllImport("user32.dll",CharSet=CharSet.Unicode)]static extern uint RegisterWindowMessage(string name);
    [DllImport("user32.dll")]static extern bool PostMessage(IntPtr window,uint message,IntPtr wParam,IntPtr lParam);
}
