using System;
using System.Collections.Generic;
using System.Text;
using Microsoft.Win32;

internal sealed class DesktopPreferences {
    const string Path=@"Software\serein\Desktop";
    internal bool AutoOutput, Hotkeys, StartInTray;
    internal string FallbackOutput;
    internal int[] Keys={83,80,78,81};
    internal DesktopPreferences Copy(){return new DesktopPreferences{AutoOutput=AutoOutput,Hotkeys=Hotkeys,StartInTray=StartInTray,FallbackOutput=FallbackOutput,Keys=(int[])Keys.Clone()};}
    internal static bool ValidKeys(int[] keys){
        if(keys==null || keys.Length!=4)return false;var used=new HashSet<int>();
        foreach(int key in keys)if(!((key>=65 && key<=90)||(key>=112 && key<=122)) || !used.Add(key))return false;
        return true;
    }
    internal static DesktopPreferences Load(){
        var result=new DesktopPreferences();
        try {using(var key=Registry.CurrentUser.OpenSubKey(Path)){
            if(key==null)return result;
            var snapshot=key.GetValue("Preferences") as byte[];
            if(snapshot!=null)return Decode(snapshot)??new DesktopPreferences();
            result.AutoOutput=Equals(key.GetValue("AutoOutput"),1);result.Hotkeys=Equals(key.GetValue("Hotkeys"),1);result.StartInTray=Equals(key.GetValue("StartInTray"),1);
            var fallback=key.GetValue("FallbackOutput") as string;
            if(WindowsAudioOutputs.ValidId(fallback))result.FallbackOutput=fallback;else result.AutoOutput=false;
            var keys=new int[4];for(int i=0;i<4;i++){var value=key.GetValue("Shortcut"+i);if(!(value is int)){result.Hotkeys=false;return result;}keys[i]=(int)value;}
            if(ValidKeys(keys))result.Keys=keys;else result.Hotkeys=false;
        }}catch(UnauthorizedAccessException){return new DesktopPreferences();}
        catch(System.Security.SecurityException){return new DesktopPreferences();}
        catch(System.IO.IOException){return new DesktopPreferences();}
        return result;
    }
    internal void Save(){
        byte[] snapshot=Encode();
        using(var key=Registry.CurrentUser.CreateSubKey(Path)){
            // One registry value prevents partial saves from mixing old and new options.
            key.SetValue("Preferences",snapshot,RegistryValueKind.Binary);
        }
    }
    internal byte[] Encode(){
        if(!ValidKeys(Keys) || (AutoOutput && !WindowsAudioOutputs.ValidId(FallbackOutput)) || (FallbackOutput!=null && FallbackOutput!="" && !WindowsAudioOutputs.ValidId(FallbackOutput)))throw new ArgumentException("Invalid desktop preferences.");
        var fallback=new UTF8Encoding(false,true).GetBytes(FallbackOutput??"");
        var bytes=new byte[6+fallback.Length];bytes[0]=1;bytes[1]=(byte)((AutoOutput?1:0)|(Hotkeys?2:0)|(StartInTray?4:0));
        for(int i=0;i<4;i++)bytes[2+i]=(byte)Keys[i];Buffer.BlockCopy(fallback,0,bytes,6,fallback.Length);return bytes;
    }
    internal static DesktopPreferences Decode(byte[] bytes){
        if(bytes==null || bytes.Length<6 || bytes.Length>4102 || bytes[0]!=1 || (bytes[1]&248)!=0)return null;
        try{
            string fallback=new UTF8Encoding(false,true).GetString(bytes,6,bytes.Length-6);
            var value=new DesktopPreferences{AutoOutput=(bytes[1]&1)!=0,Hotkeys=(bytes[1]&2)!=0,StartInTray=(bytes[1]&4)!=0,FallbackOutput=fallback==""?null:fallback};
            for(int i=0;i<4;i++)value.Keys[i]=bytes[2+i];
            if(!ValidKeys(value.Keys) || (value.AutoOutput && !WindowsAudioOutputs.ValidId(fallback)) || (fallback!="" && !WindowsAudioOutputs.ValidId(fallback)))return null;
            return value;
        }catch(DecoderFallbackException){return null;}
    }
}
