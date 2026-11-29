using System;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Threading.Tasks;
using System.Windows;

// Owns elevated extraction, permission checks, and execution. The window only requests an action.
internal static class SetupRunner {
    static DirectorySecurity ProtectedAcl() {
        var acl=new DirectorySecurity(); var admins=new SecurityIdentifier("S-1-5-32-544");
        acl.SetOwner(admins); acl.SetAccessRuleProtection(true,false);
        foreach(string sid in new[]{"S-1-5-32-544","S-1-5-18"})
            acl.AddAccessRule(new FileSystemAccessRule(new SecurityIdentifier(sid),FileSystemRights.FullControl,InheritanceFlags.ContainerInherit|InheritanceFlags.ObjectInherit,PropagationFlags.None,AccessControlType.Allow));
        return acl;
    }
    static void OrdinaryDirectory(string path) {
        if((File.GetAttributes(path)&FileAttributes.ReparsePoint)!=0) throw new IOException("Setup refuses redirected directories.");
    }
    public static int Run(string action,string token) {
        string program=Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles);
        OrdinaryDirectory(program);
        string parent=Path.Combine(program,"OpenLDAC Setup");
        if(Directory.Exists(parent)) throw new IOException("An earlier setup staging directory exists. Remove it as administrator before retrying.");
        Directory.CreateDirectory(parent,ProtectedAcl());
        string stage=Path.Combine(parent,Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(stage,ProtectedAcl());
        try {
            using(Stream payload=Assembly.GetExecutingAssembly().GetManifestResourceStream("payload.zip"))
            using(var zip=new ZipArchive(payload,ZipArchiveMode.Read)) {
                foreach(var entry in zip.Entries) {
                    string destination=Path.GetFullPath(Path.Combine(stage,entry.FullName));
                    if(!destination.StartsWith(stage+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase)) throw new IOException("Invalid package path.");
                    if(entry.FullName.EndsWith("/")) { Directory.CreateDirectory(destination); continue; }
                    Directory.CreateDirectory(Path.GetDirectoryName(destination)); entry.ExtractToFile(destination,false);
                }
            }
            string logRoot=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData),"OpenLDAC");
            if(!Directory.Exists(logRoot)) Directory.CreateDirectory(logRoot,ProtectedAcl());
            OrdinaryDirectory(logRoot);
            var logAcl=Directory.GetAccessControl(logRoot);
            if(!logAcl.AreAccessRulesProtected || logAcl.GetOwner(typeof(SecurityIdentifier)).Value!="S-1-5-32-544") throw new IOException("Setup log directory has unexpected permissions.");
            foreach(FileSystemAccessRule rule in logAcl.GetAccessRules(true,true,typeof(SecurityIdentifier))) {
                if(rule.AccessControlType==AccessControlType.Allow && rule.IdentityReference.Value!="S-1-5-32-544" && rule.IdentityReference.Value!="S-1-5-18") throw new IOException("Setup log directory allows unexpected access.");
            }
            // Create a new log file so setup never overwrites an existing path.
            var info=new ProcessStartInfo(Path.Combine(Environment.SystemDirectory,"WindowsPowerShell\\v1.0\\powershell.exe"),"-NoProfile -ExecutionPolicy Bypass -File \""+Path.Combine(stage,"Setup.ps1")+"\" -Action "+action+(action=="install"?" -AcceptTestCertificate -HeadsetToken "+token:"")) {
                UseShellExecute=false, CreateNoWindow=true, RedirectStandardOutput=true, RedirectStandardError=true
            };
            using(var process=Process.Start(info)) {
                Task<string> stdout=process.StandardOutput.ReadToEndAsync(), stderr=process.StandardError.ReadToEndAsync();
                process.WaitForExit(); Task.WaitAll(stdout,stderr);
                string log=stdout.Result+Environment.NewLine+stderr.Result;
                string path=Path.Combine(logRoot,"setup-"+DateTime.UtcNow.ToString("yyyyMMdd-HHmmss")+"-"+Guid.NewGuid().ToString("N")+".txt");
                using(var file=new FileStream(path,FileMode.CreateNew,FileAccess.Write)) using(var writer=new StreamWriter(file)) writer.Write(log);
                if(process.ExitCode!=0) MessageBox.Show(log.Length>5000?log.Substring(log.Length-5000):log,"OpenLDAC setup");
                else MessageBox.Show(action=="install"?"Installed. Choose Headphones (OpenLDAC Audio) in Windows Sound. Restart Windows if requested in the setup log.":action=="remove"?"Native playback removed. Restart Windows to finish restoring audio.":log,"OpenLDAC");
                return process.ExitCode;
            }
        } finally {
            if(stage.StartsWith(parent+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase)) { Directory.Delete(stage,true); Directory.Delete(parent,false); }
        }
    }
}
