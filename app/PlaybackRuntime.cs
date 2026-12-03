using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Security.AccessControl;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Text;

internal sealed class PlaybackRuntime {
    private static readonly SecurityIdentifier Administrators = new SecurityIdentifier("S-1-5-32-544");
    private static readonly SecurityIdentifier SystemAccount = new SecurityIdentifier("S-1-5-18");
    private readonly string source;
    private readonly string root = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "OpenLDAC");
    private readonly SortedDictionary<string, string> hashes = new SortedDictionary<string, string>(StringComparer.Ordinal);

    public string DirectoryPath { get; private set; }
    public string StatePath { get { return Path.Combine(root, "state", WindowsIdentity.GetCurrent().User.Value); } }
    public bool Ready { get { return Matches(); } }
    public bool StartsAtLogon { get { return File.Exists(Path.Combine(StatePath, "startup.txt")); } }

    public string StartupSession {
        get {
            using (var sha = SHA256.Create()) {
                // Persisted sign-in identity; the product rename must not change it.
                var name = Encoding.UTF8.GetBytes("OpenLDAC sign-in " + WindowsIdentity.GetCurrent().User.Value);
                return Hex(sha.ComputeHash(name)).Substring(0, 32).ToLowerInvariant();
            }
        }
    }

    public PlaybackRuntime(string bundle) {
        source = bundle;
        var trusted = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        using (var manifest = typeof(OpenLdac).Assembly.GetManifestResourceStream("runtime-hashes.txt")) {
            if (manifest == null) throw new InvalidOperationException("The playback manifest is missing. Rebuild the complete app bundle.");
            using (var reader = new StreamReader(manifest)) {
                string line;
                while ((line = reader.ReadLine()) != null) {
                    var fields = line.Split(' ');
                    if (fields.Length != 2 || fields[1].Length != 64) throw new InvalidDataException("Invalid playback manifest.");
                    trusted.Add(fields[0], fields[1]);
                }
            }
        }
        foreach (var name in new[] {"BarrotBinding.cs", "Session.ps1", "OpenLDACBackground.exe", "openldac-engine.exe", "openldac-sbc.dll", "openldac-aptx.dll", "openldac-opus.dll", "serein-lhdc-v5.dll"}) {
            var path = Path.Combine(bundle, name);
            string digest;
            if (!trusted.TryGetValue(name, out digest)) continue;
            if (!File.Exists(path) || !string.Equals(HashFile(path), digest, StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException("Playback files differ from this app's bundled manifest. Extract the complete release again.");
            hashes.Add(name, digest);
        }
        using (var sha = SHA256.Create()) {
            var content = Encoding.UTF8.GetBytes(string.Join("\n", hashes.Select(item => item.Key + ":" + item.Value)));
            DirectoryPath = Path.Combine(root, "runtime-" + Hex(sha.ComputeHash(content)).ToLowerInvariant().Substring(0, 32));
        }
    }

    private bool Matches() {
        if (!hashes.ContainsKey("Session.ps1") || !hashes.ContainsKey("BarrotBinding.cs") || !hashes.ContainsKey("openldac-engine.exe")) return false;
        try {
            if (!Protected(root) || !Protected(DirectoryPath)) return false;
            return hashes.All(item => {
                var path = Path.Combine(DirectoryPath, item.Key);
                return File.Exists(path) && (File.GetAttributes(path) & FileAttributes.ReparsePoint) == 0
                    && TrustedAcl(File.GetAccessControl(path)) && HashFile(path) == item.Value;
            });
        } catch (IOException) { return false; }
        catch (UnauthorizedAccessException) { return false; }
    }

    private static bool Protected(string path) {
        if (!Directory.Exists(path) || (File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) return false;
        var acl = Directory.GetAccessControl(path);
        return acl.AreAccessRulesProtected && TrustedAcl(acl);
    }

    private static bool TrustedAcl(FileSystemSecurity acl) {
        if (!Administrators.Equals(acl.GetOwner(typeof(SecurityIdentifier)))) return false;
        const FileSystemRights allowed = FileSystemRights.ReadAndExecute | FileSystemRights.Synchronize;
        return acl.GetAccessRules(true, true, typeof(SecurityIdentifier)).Cast<FileSystemAccessRule>().All(rule =>
            rule.AccessControlType == AccessControlType.Deny || Administrators.Equals(rule.IdentityReference)
            || SystemAccount.Equals(rule.IdentityReference) || (rule.FileSystemRights & ~allowed) == 0);
    }

    public Process Install() {
        if (!hashes.ContainsKey("Session.ps1") || !hashes.ContainsKey("BarrotBinding.cs") || !hashes.ContainsKey("openldac-engine.exe"))
            throw new InvalidOperationException("Extract the full serein bundle before setting up playback.");
        string script;
        using (var resource = typeof(OpenLdac).Assembly.GetManifestResourceStream("InstallRuntime.ps1"))
        using (var reader = new StreamReader(resource)) script = reader.ReadToEnd();
        var source64 = Convert.ToBase64String(Encoding.Unicode.GetBytes(source));
        var variables = "$source=[Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('" + source64 + "'));"
            + "$runtimeId='" + Path.GetFileName(DirectoryPath) + "';"
            + "$expected=@{" + string.Join(";", hashes.Select(item => "'" + item.Key + "'='" + item.Value + "'")) + "};\n";
        var encoded = Convert.ToBase64String(Encoding.Unicode.GetBytes(variables + script));
        return Process.Start(new ProcessStartInfo {
            FileName = Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe"),
            Arguments = "-NoLogo -NoProfile -NonInteractive -EncodedCommand " + encoded,
            Verb = "runas", UseShellExecute = true, WindowStyle = ProcessWindowStyle.Hidden
        });
    }

    public Process ConfigureStartup(bool enable, string instance, string address, int bitrate) {
        if (enable && !Ready) throw new InvalidOperationException("Set up USB playback first.");
        if (enable && !hashes.ContainsKey("OpenLDACBackground.exe"))
            throw new InvalidOperationException("Extract the full bundle before enabling background playback.");
        var session = StartupSession;
        var control = Path.Combine(OpenLdac.Data, "sessions", session);
        Directory.CreateDirectory(control);
        string script;
        using (var resource = typeof(OpenLdac).Assembly.GetManifestResourceStream("ConfigureStartup.ps1"))
        using (var reader = new StreamReader(resource)) script = reader.ReadToEnd();
        var variables = "$enable=" + (enable ? "$true" : "$false") + ";\n"
            + "$sid=" + PowerShellString(WindowsIdentity.GetCurrent().User.Value) + ";\n"
            + "$id=" + PowerShellString(session) + ";\n"
            + "$runtime=" + PowerShellString(DirectoryPath) + ";\n"
            + "$instance=" + PowerShellString(instance) + ";\n"
            + "$address=" + PowerShellString(address) + ";\n"
            + "$rate=" + bitrate.ToString(System.Globalization.CultureInfo.InvariantCulture) + ";\n"
            + "$expectedSession=" + PowerShellString(enable ? hashes["Session.ps1"] : "") + ";\n"
            + "$expectedLauncher=" + PowerShellString(enable ? hashes["OpenLDACBackground.exe"] : "") + ";\n";
        var encoded = Convert.ToBase64String(Encoding.Unicode.GetBytes(variables + script));
        return Process.Start(new ProcessStartInfo {
            FileName = Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe"),
            Arguments = "-NoLogo -NoProfile -NonInteractive -EncodedCommand " + encoded,
            Verb = "runas", UseShellExecute = true, WindowStyle = ProcessWindowStyle.Hidden
        });
    }

    private static string PowerShellString(string value) { return "'" + (value ?? "").Replace("'", "''") + "'"; }

    private static string HashFile(string path) {
        using (var file = File.OpenRead(path))
        using (var sha = SHA256.Create()) return Hex(sha.ComputeHash(file));
    }

    private static string Hex(byte[] digest) { return BitConverter.ToString(digest).Replace("-", ""); }
}
