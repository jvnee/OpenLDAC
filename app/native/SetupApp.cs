using System;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Security.AccessControl;
using System.Security.Principal;
using System.ServiceProcess;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media;
using System.Text;

class OpenLdacSetup {
    const string ServiceName = "OpenLDACNativeLab";
    const string Guide = "https://github.com/jvnee/OpenLDAC/blob/main/docs/SETUP.md";
    static Window window;
    static TextBlock state, detail;
    static Button install, remove;
    static CheckBox consent;
    static ComboBox headphones;
    static TextBlock adapter;
    static bool busy;

    [STAThread] static int Main(string[] args) {
        try {
            if (args.Length == 1 && args[0] == "--verify") {
                using (Stream payload = Assembly.GetExecutingAssembly().GetManifestResourceStream("payload.zip"))
                using (var zip = new ZipArchive(payload, ZipArchiveMode.Read)) {
                    if (zip.GetEntry("manifest.json") == null || zip.GetEntry("Setup.ps1") == null) return 1;
                    return 0;
                }
            }
            if ((args.Length == 1 || args.Length == 2) && (args[0] == "--install" || args[0] == "--remove" || args[0] == "--check")) {
                if (!new WindowsPrincipal(WindowsIdentity.GetCurrent()).IsInRole(WindowsBuiltInRole.Administrator)) return 5;
                string token=args.Length==2?args[1]:"";
                if(token.Length>4096 || (token.Length>0 && !System.Text.RegularExpressions.Regex.IsMatch(token,@"^[A-Za-z0-9+/=]+$"))) return 2;
                return RunSetup(args[0].Substring(2),token);
            }
            if (args.Length != 0) return 2;
            BuildWindow();
            new Application().Run(window);
            return 0;
        } catch (Exception error) {
            MessageBox.Show(error.Message, "OpenLDAC", MessageBoxButton.OK, MessageBoxImage.Information);
            return 1;
        }
    }

    static void BuildWindow() {
        using (Stream markup = Assembly.GetExecutingAssembly().GetManifestResourceStream("Setup.xaml")) {
            window = (Window)XamlReader.Load(markup);
        }

        state=(TextBlock)window.FindName("State"); detail=(TextBlock)window.FindName("Detail");
        consent=(CheckBox)window.FindName("Consent"); install=(Button)window.FindName("Install"); remove=(Button)window.FindName("Remove");
        headphones=(ComboBox)window.FindName("Headphones"); adapter=(TextBlock)window.FindName("Adapter");
        headphones.SelectionChanged += (sender,e) => { var device=headphones.SelectedItem as OpenLdacDeviceSetup.Headset; adapter.Text=device==null?"Pair headphones in Windows Bluetooth, then refresh.":"Adapter: "+device.Adapter+". Windows manages this radio."; Refresh(); };
        ((Button)window.FindName("Refresh")).Click += (sender,e) => LoadHeadphones();
        install.Click += async (sender, e) => await Elevate("--install");
        remove.Click += async (sender, e) => {
            if (MessageBox.Show("Stop native playback and restore the Microsoft XM5 audio driver? Restart Windows afterward.","Remove OpenLDAC",MessageBoxButton.OKCancel)==MessageBoxResult.OK) await Elevate("--remove");
        };
        ((Button)window.FindName("Help")).Click += (sender,e) => Open(Guide);
        ((Button)window.FindName("Sound")).Click += (sender,e) => Open("ms-settings:sound");
        consent.Checked += (sender,e) => Refresh(); consent.Unchecked += (sender,e) => Refresh();
        window.Closing += (sender,e) => { if (busy) e.Cancel=true; };
        LoadHeadphones(); Refresh();
    }
    static void Open(string destination) { Process.Start(new ProcessStartInfo(destination) { UseShellExecute=true }); }
    static bool Installed() {
        try { using(var service=new ServiceController(ServiceName)) { var status=service.Status; return true; } }
        catch(InvalidOperationException) { return false; }
    }
    static void Refresh() {
        bool installed=Installed();
        state.Text=installed ? "Native playback is installed." : "LDAC, with the app closed.";
        detail.Text=installed ? "Choose Headphones (OpenLDAC Audio) in Windows Sound. The background service starts with Windows and reconnects when you turn the headset on." : "Install once, select the OpenLDAC audio output, then turn your headphones on to listen. Windows keeps control of your Bluetooth adapter.";
        install.IsEnabled=!busy && !installed && consent.IsChecked==true && headphones.SelectedItem!=null; remove.IsEnabled=!busy && installed; consent.IsEnabled=!busy && !installed; headphones.IsEnabled=!busy && !installed;
    }
    static void LoadHeadphones() {
        try { headphones.ItemsSource=OpenLdacDeviceSetup.Headsets(); if(headphones.Items.Count>0) headphones.SelectedIndex=0; else adapter.Text="Pair headphones in Windows Bluetooth, then refresh."; }
        catch(Exception error) { adapter.Text="Could not read paired devices: "+error.Message; }
    }
    static async Task Elevate(string action) {
        busy=true; Refresh(); state.Text="Waiting for Windows setup...";
        try {
            string exe=Assembly.GetExecutingAssembly().Location;
            var headset=headphones.SelectedItem as OpenLdacDeviceSetup.Headset;
            string token=action=="--install" && headset!=null ? " "+Convert.ToBase64String(Encoding.UTF8.GetBytes(headset.Instance)) : "";
            using(var process=Process.Start(new ProcessStartInfo(exe,action+token) { UseShellExecute=true, Verb="runas" })) {
                int result=await Task.Run(() => { process.WaitForExit(); return process.ExitCode; });
                if(result!=0) MessageBox.Show("Setup did not complete. The elevated setup window shows the reason. Your setup log is in ProgramData\\OpenLDAC.","OpenLDAC");
            }
        } catch(System.ComponentModel.Win32Exception error) {
            MessageBox.Show(error.NativeErrorCode==1223 ? "Windows setup was cancelled." : error.Message,"OpenLDAC");
        } finally { busy=false; Refresh(); }
    }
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
    static int RunSetup(string action,string token) {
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
            // Only write logs in this invocation's protected staging directory, then copy to a new file.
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
