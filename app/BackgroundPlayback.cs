using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Security.Principal;
using System.Text.RegularExpressions;

internal static class BackgroundPlayback {
    private static int Main(string[] args) {
        if (args.Length != 5 ||
            !Regex.IsMatch(args[0], @"\AUSB\\VID_33FA&PID_001[02]\\[A-Za-z0-9&_.-]+\z", RegexOptions.IgnoreCase) ||
            !Regex.IsMatch(args[1], @"\A[a-f0-9]{32}\z") ||
            !Regex.IsMatch(args[2], @"\A[A-Fa-f0-9]{12}\z") ||
            !Regex.IsMatch(args[3], @"\A(?:330|660|990)\z") ||
            args[4] != WindowsIdentity.GetCurrent().User.Value) return 2;

        var directory = AppDomain.CurrentDomain.BaseDirectory.TrimEnd(Path.DirectorySeparatorChar);
        var root = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "OpenLDAC");
        if (!root.Equals(Path.GetDirectoryName(directory), StringComparison.OrdinalIgnoreCase) ||
            !Regex.IsMatch(Path.GetFileName(directory), @"\Aruntime-[a-f0-9]{32}\z")) return 3;

        var shell = Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe");
        var script = Path.Combine(directory, "Session.ps1");
        try {
            string owner;
            using (var self = Process.GetCurrentProcess()) {
                owner = self.Id.ToString(CultureInfo.InvariantCulture) + " -OwnerStarted "
                    + self.StartTime.ToFileTimeUtc().ToString(CultureInfo.InvariantCulture);
            }
            var command = "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File \"" + script
                + "\" -Action play -Instance \"" + args[0] + "\" -Session " + args[1] + " -Address " + args[2]
                + " -Bitrate " + args[3] + " -Codec ldac -AtLogon -Owner " + owner + " -OwnerSid " + args[4];
            using (var worker = Process.Start(new ProcessStartInfo {
                FileName = shell,
                Arguments = command,
                WorkingDirectory = directory,
                UseShellExecute = false,
                CreateNoWindow = true
            })) {
                if (worker == null) return 4;
                worker.WaitForExit();
                return worker.ExitCode;
            }
        } catch (System.ComponentModel.Win32Exception) {
            return 4;
        }
    }
}
