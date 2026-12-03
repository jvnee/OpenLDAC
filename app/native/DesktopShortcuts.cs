using System;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;

internal sealed class DesktopShortcuts : IDisposable {
    readonly Window window;readonly Action<int> action;HwndSource source;IntPtr handle;
    bool enabled,disposed;
    const int FirstId=0x5E10;
    internal DesktopShortcuts(Window window,Action<int> action){this.window=window;this.action=action;}
    internal bool SetEnabled(bool value,int[] keys){
        Unregister();if(!value)return true;
        if(disposed || !DesktopPreferences.ValidKeys(keys))return false;
        handle=new WindowInteropHelper(window).Handle;if(handle==IntPtr.Zero)return false;
        source=HwndSource.FromHwnd(handle);if(source==null)return false;
        source.AddHook(Hook);
        for(int i=0;i<4;i++)if(!RegisterHotKey(handle,FirstId+i,0x4003,(uint)keys[i])){Unregister();return false;}
        enabled=true;return true;
    }
    IntPtr Hook(IntPtr hwnd,int message,IntPtr wParam,IntPtr lParam,ref bool handled){
        if(enabled && !disposed && message==0x0312){
            long index=wParam.ToInt64()-FirstId;
            if(index>=0 && index<4){int selected=(int)index;handled=true;window.Dispatcher.BeginInvoke(new Action(()=>{if(!disposed)action(selected);}));}
        }
        return IntPtr.Zero;
    }
    void Unregister(){
        enabled=false;if(handle!=IntPtr.Zero)for(int i=0;i<4;i++)UnregisterHotKey(handle,FirstId+i);
        if(source!=null){if(!source.IsDisposed)source.RemoveHook(Hook);source=null;}
    }
    public void Dispose(){if(disposed)return;Unregister();disposed=true;}
    [DllImport("user32.dll",SetLastError=true)]static extern bool RegisterHotKey(IntPtr window,int id,uint modifiers,uint key);
    [DllImport("user32.dll")]static extern bool UnregisterHotKey(IntPtr window,int id);
}
