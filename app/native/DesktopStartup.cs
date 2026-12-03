using System;
using System.IO;
using System.Reflection;
using System.Security.Cryptography;
using Microsoft.Win32;

internal static class DesktopStartup {
    const string RunKey=@"Software\Microsoft\Windows\CurrentVersion\Run";
    const string ValueName="serein desktop";
    internal static void Configure(bool enabled){
        using(var run=Registry.CurrentUser.CreateSubKey(RunKey)){
            if(!enabled){run.DeleteValue(ValueName,false);return;}
            string source=Assembly.GetExecutingAssembly().Location;
            string hash;
            using(var stream=File.OpenRead(source))using(var digest=SHA256.Create())hash=BitConverter.ToString(digest.ComputeHash(stream)).Replace("-","").ToLowerInvariant();
            string root=System.IO.Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"serein","Desktop");
            string folder=System.IO.Path.Combine(root,hash.Substring(0,20));
            foreach(string path in new[]{System.IO.Path.GetDirectoryName(root),root,folder}){
                if(Directory.Exists(path) && (File.GetAttributes(path)&FileAttributes.ReparsePoint)!=0)throw new IOException("The background app directory is redirected.");
                Directory.CreateDirectory(path);
                if((File.GetAttributes(path)&FileAttributes.ReparsePoint)!=0)throw new IOException("The background app directory is redirected.");
            }
            string target=System.IO.Path.Combine(folder,"serein.exe");
            if(File.Exists(target) && (File.GetAttributes(target)&FileAttributes.ReparsePoint)!=0)throw new IOException("The background app file is redirected.");
            if(!File.Exists(target))File.Copy(source,target,false);
            using(var stream=File.OpenRead(target))using(var digest=SHA256.Create()){
                string actual=BitConverter.ToString(digest.ComputeHash(stream)).Replace("-","").ToLowerInvariant();
                if(actual!=hash)throw new IOException("The background app does not match this build.");
            }
            run.SetValue(ValueName,"\""+target+"\" --tray",RegistryValueKind.String);
        }
    }
}
