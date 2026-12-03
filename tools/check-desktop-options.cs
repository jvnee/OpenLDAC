using System;
using System.Collections.Generic;
using System.Reflection;
using System.Threading.Tasks;
using System.Windows.Controls;

internal static class DesktopOptionChecks {
    static readonly BindingFlags Fields=BindingFlags.Instance|BindingFlags.NonPublic;
    static T Field<T>(object value,string name){return (T)value.GetType().GetField(name,Fields).GetValue(value);}
    static void Assert(bool value){if(!value)throw new Exception("Desktop settings regression.");}
    internal static void Run(){
        Assert(DesktopPreferences.ValidKeys(new[]{83,80,78,81}));
        Assert(!DesktopPreferences.ValidKeys(new[]{83,83,78,81}));
        Assert(!DesktopPreferences.ValidKeys(new[]{83,80,78,123})); // F12 is reserved by Windows.
        Assert(!DesktopPreferences.ValidKeys(new[]{83,80,78,46}));
        var stored=new DesktopPreferences{AutoOutput=true,Hotkeys=true,StartInTray=true,FallbackOutput="speakers"};
        var roundtrip=DesktopPreferences.Decode(stored.Encode());Assert(roundtrip.AutoOutput && roundtrip.Hotkeys && roundtrip.StartInTray && roundtrip.FallbackOutput=="speakers");
        byte[] malformed=stored.Encode();malformed[1]=255;Assert(DesktopPreferences.Decode(malformed)==null);
        malformed=stored.Encode();malformed[3]=malformed[2];Assert(DesktopPreferences.Decode(malformed)==null);
        Assert(DesktopPreferences.Decode(new byte[]{1,0,83,80,78,81,255})==null);
        int saves=0;bool reject=false;DesktopPreferences saved=null;
        var panel=new DesktopSettingsPanel(new DesktopPreferences(),value=>{
            saves++;if(reject)return Task.FromResult("A shortcut is already registered.");
            saved=value.Copy();return Task.FromResult<string>(null);
        },()=>Task.FromResult<IList<AudioOutput>>(new List<AudioOutput>{new AudioOutput{Id="speakers",Name="Desk speakers"}}));
        Assert(saves==0);
        var automatic=Field<CheckBox>(panel,"autoOutput");automatic.IsChecked=true;
        Assert(automatic.Foreground==System.Windows.Media.Brushes.WhiteSmoke);
        Assert(saves==0 && automatic.IsChecked==false);
        panel.RefreshOutputs().GetAwaiter().GetResult();Assert(saves==0);
        var fallback=Field<ComboBox>(panel,"fallback");fallback.SelectedIndex=0;
        Assert(saved!=null && saved.FallbackOutput=="speakers" && !saved.AutoOutput);
        automatic.IsChecked=true;Assert(saved.AutoOutput);
        int before=saves;var keys=Field<ComboBox[]>(panel,"keys");
        keys[0].SelectedIndex=15; // P duplicates Pause's default key.
        Assert(saves==before && keys[0].SelectedIndex==18);
        var shortcuts=Field<CheckBox>(panel,"hotkeys");reject=true;shortcuts.IsChecked=true;
        Assert(shortcuts.IsChecked==false && !saved.Hotkeys);
        Assert(System.Windows.Automation.AutomationProperties.GetName(fallback).Length>0);
        Console.WriteLine("Desktop settings require a fallback, reject duplicate/reserved keys, revert failed saves and never save during refresh. No registry or hotkey was changed.");
    }
}
