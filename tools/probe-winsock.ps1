$ErrorActionPreference = 'Stop'

if (-not ('OpenLdac.WinsockProbe' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

namespace OpenLdac {
    public static class WinsockProbe {
        private const int AfBluetooth = 32;
        private const int SockStream = 1;
        private const int BthProtoRfcomm = 3;
        private const int BthProtoL2cap = 0x0100;

        [StructLayout(LayoutKind.Sequential, Pack = 1)]
        private struct BluetoothAddress {
            public ushort Family;
            public ulong Address;
            public Guid Service;
            public uint Port;
        }

        [DllImport("ws2_32.dll")]
        private static extern int WSAStartup(ushort version, IntPtr data);
        [DllImport("ws2_32.dll")]
        private static extern int WSACleanup();
        [DllImport("ws2_32.dll")]
        private static extern int WSAGetLastError();
        [DllImport("ws2_32.dll")]
        private static extern UIntPtr socket(int family, int type, int protocol);
        [DllImport("ws2_32.dll")]
        private static extern int bind(UIntPtr handle, ref BluetoothAddress address, int length);
        [DllImport("ws2_32.dll")]
        private static extern int closesocket(UIntPtr handle);

        public static string[] Run() {
            var data = Marshal.AllocHGlobal(512);
            try {
                int result = WSAStartup(0x0202, data);
                if (result != 0) throw new InvalidOperationException("WSAStartup failed: " + result);
                try {
                    return new[] { Probe("RFCOMM", BthProtoRfcomm), Probe("L2CAP", BthProtoL2cap) };
                } finally { WSACleanup(); }
            } finally { Marshal.FreeHGlobal(data); }
        }

        private static string Probe(string name, int protocol) {
            var handle = socket(AfBluetooth, SockStream, protocol);
            ulong invalidSocket = UIntPtr.Size == 8 ? ulong.MaxValue : uint.MaxValue;
            if (handle.ToUInt64() == invalidSocket)
                return name + " socket=WSA " + WSAGetLastError() + " bind=not attempted";

            try {
                var any = new BluetoothAddress { Family = AfBluetooth, Port = 0 };
                int result = bind(handle, ref any, Marshal.SizeOf(typeof(BluetoothAddress)));
                string outcome = result == 0 ? "ok" : "WSA " + WSAGetLastError();
                return name + " socket=ok bind=" + outcome;
            } finally { closesocket(handle); }
        }
    }
}
'@
}

"Windows build $([Environment]::OSVersion.Version.Build), PowerShell $($PSVersionTable.PSVersion)"
[OpenLdac.WinsockProbe]::Run()
