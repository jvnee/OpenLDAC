using System;
using System.IO;
internal static class AdapterBondCheck {
    static int Main(string[] args) {
        string root = args[0];
        string a = @"USB\VID_33FA&PID_0010\test-a";
        string b = @"USB\VID_33FA&PID_0010\test-b";
        string peer = "123456789abc";
        Directory.CreateDirectory(Path.Combine(root, "bonds"));
        File.WriteAllText(Path.Combine(root, "bonds", "000000000001-" + peer + ".key"), "fixture");
        File.WriteAllText(Path.Combine(root, "controllers.json"), "{\"USB\\\\VID_33FA&PID_0010\\\\test-a\":\"000000000001\",\"USB\\\\VID_33FA&PID_0010\\\\test-b\":\"000000000002\"}");
        if (!Devices.HasOpenLdacBond(root, a, peer)) return 1;
        if (Devices.HasOpenLdacBond(root, b, peer)) return 2;
        File.WriteAllText(Path.Combine(root, "controllers.json"), "null");
        if (Devices.HasOpenLdacBond(root, a, peer)) return 3;
        File.WriteAllText(Path.Combine(root, "controllers.json"), "{broken");
        if (Devices.HasOpenLdacBond(root, a, peer)) return 4;
        Console.WriteLine("Adapter-specific bonds and damaged identity records checked.");
        return 0;
    }
}
