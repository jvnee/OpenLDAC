using System;

internal sealed class PeerStatus {
    public readonly bool Connected;
    public readonly int? Battery;
    public PeerStatus(bool connected, int? battery) { Connected = connected; Battery = battery; }
}

internal static partial class Devices {
    internal static PeerStatus Status(string id, bool readBattery) {
        bool connected = HeadphoneBattery.Connected(id);
        return new PeerStatus(connected, connected && readBattery ? HeadphoneBattery.Read(id) : null);
    }
    internal static int? BatteryFromWindows(string id, bool includeSavedDevices = false) {
        return HeadphoneBattery.Read(id, includeSavedDevices);
    }
}
