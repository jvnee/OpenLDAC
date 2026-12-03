using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Win32.SafeHandles;

internal sealed class PlaybackPreferences {
    internal byte Mode, Latency, Depth, Rate, Comparison, Codec, Bitpool;
    internal bool SbcOverride;
    internal bool IsLdac { get { return Codec == 0 || Codec == 6; } }
    internal bool Enabled = true;
    internal PlaybackPreferences Copy() { return new PlaybackPreferences { Mode = Mode, Latency = Latency, Enabled = Enabled, Depth = Depth, Rate = Rate, Comparison = Comparison, Codec = Codec, Bitpool = Bitpool, SbcOverride = SbcOverride }; }
}
internal sealed class PlaybackControlReply {
    internal bool Available;
    internal string Error;
    internal ulong Key;
    internal uint Revision;
    internal byte EffectiveQuality, Phase, Reason;
    internal byte MaximumCodec = 3;
    internal PlaybackPreferences Preferences = new PlaybackPreferences();
}
internal static class PlaybackControlClient {
    const string Pipe = @"\\.\pipe\OpenLDAC.Playback.v4";
    internal static ulong DeviceKey(string identity) {
        string address = HeadphoneBattery.Address(identity);
        if (address == null || address == "000000000000" || address == "FFFFFFFFFFFF") return 0;
        ulong hash = 0xcbf29ce484222325;
        foreach (char value in address) hash = unchecked((hash ^ value) * 0x100000001b3);
        return Math.Max(1UL, hash);
    }
    internal static byte[] Encode(byte command, ulong key, PlaybackPreferences settings) {
        if (command > 2 || (command != 0 && key == 0) || settings.Mode > 3 || settings.Latency > 2 || settings.Depth > 3 || settings.Rate > 4 || settings.Comparison > 2 || settings.Codec > 7 || settings.Bitpool == 1 || settings.Bitpool > 250) throw new ArgumentException("Invalid playback preference.");
        var request = new byte[24]; Encoding.ASCII.GetBytes("OLDC").CopyTo(request, 0); request[4] = 7; request[5] = command;
        if (command == 1) { request[6] = settings.Mode; request[7] = settings.Latency; request[8] = settings.Enabled ? (byte)1 : (byte)0; request[9] = settings.Depth; request[10] = settings.Rate; request[11] = settings.Comparison; request[12] = settings.Codec; }
        if (command == 1) { request[13] = settings.Bitpool; request[14] = settings.SbcOverride ? (byte)1 : (byte)0; }
        BitConverter.GetBytes(key).CopyTo(request, 16); return request;
    }
    internal static PlaybackControlReply Decode(byte[] bytes, ulong expectedKey) {
        if (bytes == null || bytes.Length != 32 || Encoding.ASCII.GetString(bytes, 0, 4) != "OLDR" || (bytes[4] != 4 && bytes[4] != 5 && bytes[4] != 6 && bytes[4] != 7) || bytes[5] > 4 || bytes[6] > 3 || bytes[7] > 2 || bytes[8] > 1 || bytes[9] < 1 || bytes[9] > 3 || bytes[10] > 4 || bytes[11] > 3 || bytes[12] > 3 || bytes[13] > 4) return Unavailable("The playback service returned an unsupported response.");
        if (bytes[14] > 2 || bytes[15] > (bytes[4] == 7 ? 7 : bytes[4] == 6 ? 6 : bytes[4] == 5 ? 5 : 3)) return Unavailable("Unsupported playback response.");
        if (bytes[28] == 1 || bytes[28] > 250 || bytes[29] > 1) return Unavailable("Unsupported SBC response.");
        for (int i = 30; i < 32; i++) if (bytes[i] != 0) return Unavailable("Unsupported playback response.");
        ulong key = BitConverter.ToUInt64(bytes, 16);
        if (bytes[5] == 4 || key == 0) return Unavailable("Playback settings load when the configured headphones become available.");
        if (key == 0 || (expectedKey != 0 && key != expectedKey) || bytes[5] == 3) return Unavailable("The selected headphones changed. Refresh the device before changing settings.");
        if (bytes[5] != 0) return Unavailable(bytes[5] == 2 ? "Could not save the settings. No changes were applied." : "Playback controls are not ready yet.");
        return new PlaybackControlReply { Available = true, MaximumCodec = bytes[4] == 7 ? (byte)7 : bytes[4] == 6 ? (byte)6 : bytes[4] == 5 ? (byte)5 : (byte)3, Key = key, Revision = BitConverter.ToUInt32(bytes, 24), EffectiveQuality = bytes[9], Phase = bytes[10], Reason = bytes[11], Preferences = new PlaybackPreferences { Mode = bytes[6], Latency = bytes[7], Enabled = bytes[8] != 0, Depth = bytes[12], Rate = bytes[13], Comparison = bytes[14], Codec = bytes[15], Bitpool = bytes[28], SbcOverride = bytes[29] != 0 } };
    }
    internal static Task<PlaybackControlReply> Exchange(byte command, ulong key, PlaybackPreferences settings) {
        return Task.Run(() => {
            if (key == 0) return Unavailable("Select the configured headphones to use playback controls.");
            try { return Send(Encode(command, key, settings), key); }
            catch (Exception error) {
                if (!(error is Win32Exception) && !(error is System.IO.IOException) && !(error is UnauthorizedAccessException) && !(error is TimeoutException)) throw;
                return Unavailable("Could not confirm playback settings. Refresh to reconnect to the updated service.");
            }
        });
    }
    static PlaybackControlReply Unavailable(string reason) { return new PlaybackControlReply { Error = reason }; }
    internal static bool NeedsLegacyProtocol(byte[] request, byte[] reply) {
        return request != null && request.Length == 24 && request[4] >= 5 &&
            reply != null && reply.Length == 32 && Encoding.ASCII.GetString(reply,0,4)=="OLDR" &&
            reply[4] < request[4] && reply[4]>=4 && reply[5]==1;
    }
    static PlaybackControlReply Send(byte[] request, ulong key) {
        var elapsed = Stopwatch.StartNew();
        SafeFileHandle handle;
        while (true) {
            // Request byte exchange rights without FILE_CREATE_PIPE_INSTANCE.
            // Identification-only SQOS prevents a fake server impersonating us.
            handle = CreateFileW(Pipe, 0x12019b, 0, IntPtr.Zero, 3, 0x00110000, IntPtr.Zero);
            if (!handle.IsInvalid) break;
            int code = Marshal.GetLastWin32Error(); handle.Dispose();
            if (code != 231 || elapsed.ElapsedMilliseconds >= 1500) throw new Win32Exception(code);
            WaitNamedPipeW(Pipe, 100);
        }
        using (handle) {
            uint pid;
            if (!GetNamedPipeServerProcessId(handle, out pid) || pid == 0 || pid != ServiceProcessId()) throw new System.IO.IOException("Unverified playback service.");
            uint mode = 1;
            if (!SetNamedPipeHandleState(handle, ref mode, IntPtr.Zero, IntPtr.Zero)) throw new Win32Exception(Marshal.GetLastWin32Error());
            uint written;
            if (!WriteFile(handle, request, (uint)request.Length, out written, IntPtr.Zero) || written != request.Length) throw new System.IO.IOException("Playback request did not complete.");
            byte[] reply = new byte[32]; int offset = 0;
            while (offset < reply.Length) {
                if (elapsed.ElapsedMilliseconds >= 1500) throw new TimeoutException();
                uint available;
                if (!PeekNamedPipe(handle, IntPtr.Zero, 0, IntPtr.Zero, out available, IntPtr.Zero)) throw new Win32Exception(Marshal.GetLastWin32Error());
                if (available == 0) { Thread.Sleep(10); continue; }
                if (available > reply.Length - offset) throw new System.IO.IOException("Oversized playback response.");
                byte[] part = new byte[available]; uint read;
                if (!ReadFile(handle, part, available, out read, IntPtr.Zero) || read == 0) throw new System.IO.IOException("Incomplete playback response.");
                Buffer.BlockCopy(part, 0, reply, offset, (int)read); offset += (int)read;
            }
            if (NeedsLegacyProtocol(request,reply)) {
                byte next = (byte)(request[4]-1);
                if (request[12] > (next==6 ? 6 : next==5 ? 5 : 3)) return Unavailable("Install the updated playback service to use the selected encoder or codec.");
                request[4] = next;
                handle.Dispose(); // The single-instance server waits for the old client to close.
                return Send(request, key);
            }
            return Decode(reply, key);
        }
    }
    static uint ServiceProcessId() {
        IntPtr manager = OpenSCManagerW(null, null, 1);
        if (manager == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
        try {
            IntPtr service = OpenServiceW(manager, "OpenLDACNativeLab", 4);
            if (service == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
            try {
                ServiceStatus status; uint needed;
                if (!QueryServiceStatusEx(service, 0, out status, (uint)Marshal.SizeOf(typeof(ServiceStatus)), out needed) || status.State != 4) throw new System.IO.IOException("Playback service is not running.");
                return status.Process;
            } finally { CloseServiceHandle(service); }
        } finally { CloseServiceHandle(manager); }
    }
    [StructLayout(LayoutKind.Sequential)] struct ServiceStatus { internal uint Type, State, Accepted, Exit, SpecificExit, Checkpoint, WaitHint, Process, Flags; }
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern SafeFileHandle CreateFileW(string name, uint access, uint share, IntPtr security, uint creation, uint flags, IntPtr template);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool GetNamedPipeServerProcessId(SafeFileHandle pipe, out uint pid);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool WaitNamedPipeW(string name, uint milliseconds);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool SetNamedPipeHandleState(SafeFileHandle pipe, ref uint mode, IntPtr count, IntPtr timeout);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool PeekNamedPipe(SafeFileHandle pipe, IntPtr buffer, uint count, IntPtr read, out uint available, IntPtr remaining);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool ReadFile(SafeFileHandle file, [Out] byte[] bytes, uint count, out uint read, IntPtr overlapped);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool WriteFile(SafeFileHandle file, byte[] bytes, uint count, out uint written, IntPtr overlapped);
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr OpenSCManagerW(string machine, string database, uint access);
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr OpenServiceW(IntPtr manager, string service, uint access);
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool QueryServiceStatusEx(IntPtr service, int level, out ServiceStatus status, uint size, out uint needed);
    [DllImport("advapi32.dll")] static extern bool CloseServiceHandle(IntPtr handle);
}
