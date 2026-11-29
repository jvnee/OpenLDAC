using System;
using System.IO;

internal static class OpenLdac {
    public static string Data = Path.GetTempPath();
    static int Main(string[] args) {
        string bundle = args[0];
        try {
            new PlaybackRuntime(bundle);
            foreach (string name in new[] {"Session.ps1", "openldac-engine.exe", "openldac-sbc.dll"}) {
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
