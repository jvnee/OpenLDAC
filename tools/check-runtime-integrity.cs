using System;
using System.IO;

internal static class OpenLdac {
    public static string Data = Path.GetTempPath();
    static int Main(string[] args) {
        string bundle = args[0];
        try {
            var runtime = new PlaybackRuntime(bundle);
            using (var sha = System.Security.Cryptography.SHA256.Create()) {
                string sid = System.Security.Principal.WindowsIdentity.GetCurrent().User.Value;
                string expected = BitConverter.ToString(sha.ComputeHash(System.Text.Encoding.UTF8.GetBytes("OpenLDAC sign-in " + sid))).Replace("-", "").Substring(0,32).ToLowerInvariant();
                if (runtime.StartupSession != expected) throw new Exception("Rename changed the saved sign-in session identity.");
            }
            foreach (string name in new[] {"Session.ps1", "openldac-engine.exe", "openldac-sbc.dll", "serein-lhdc-v5.dll"}) {
                string path = Path.Combine(bundle, name);
                byte[] original = File.ReadAllBytes(path);
                File.WriteAllText(path, "replaced before launch");
                bool rejected = false;
                try { new PlaybackRuntime(bundle); }
                catch (InvalidDataException) { rejected = true; }
                File.WriteAllBytes(path, original);
                if (!rejected) throw new Exception("Accepted replaced " + name);
            }
            string missing = Path.Combine(bundle, "openldac-sbc.dll");
            File.Delete(missing);
            bool missingRejected = false;
            try { new PlaybackRuntime(bundle); }
            catch (InvalidDataException) { missingRejected = true; }
            if (!missingRejected) throw new Exception("Accepted a missing codec DLL");
            Console.WriteLine("Embedded manifest rejects replaced scripts, engine, and codec DLLs.");
            return 0;
        } catch (Exception error) { Console.Error.WriteLine(error); return 1; }
    }
}
