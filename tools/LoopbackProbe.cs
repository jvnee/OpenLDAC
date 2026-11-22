using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;

namespace OpenLdac {
    public static class LoopbackProbe {
        [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
        private class DeviceEnumerator { }

        [ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IDeviceEnumerator {
            void EnumAudioEndpoints(int flow, uint state, out IntPtr devices);
            void GetDefaultAudioEndpoint(int flow, int role, out IDevice device);
        }

        [ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IDevice {
            void Activate(ref Guid iid, uint context, IntPtr parameters, [MarshalAs(UnmanagedType.IUnknown)] out object client);
            void OpenPropertyStore(uint mode, out IntPtr store);
            void GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
        }

        [ComImport, Guid("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IAudioClient {
            void Initialize(int mode, uint flags, long duration, long periodicity, IntPtr format, IntPtr session);
            void GetBufferSize(out uint frames);
            void GetStreamLatency(out long latency);
            void GetCurrentPadding(out uint frames);
            void IsFormatSupported(int mode, IntPtr format, out IntPtr closest);
            void GetMixFormat(out IntPtr format);
            void GetDevicePeriod(out long defaultPeriod, out long minimumPeriod);
            void Start();
            void Stop();
            void Reset();
            void SetEventHandle(IntPtr handle);
            void GetService(ref Guid iid, [MarshalAs(UnmanagedType.IUnknown)] out object service);
        }

        [ComImport, Guid("C8ADBD64-E71E-48A0-A4DE-185C395CD317"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IAudioCaptureClient {
            void GetBuffer(out IntPtr data, out int frames, out uint flags, out ulong position, out ulong clock);
            void ReleaseBuffer(int frames);
            void GetNextPacketSize(out uint frames);
        }

        private const uint ClsctxInprocServer = 1;
        private const uint StreamFlagsLoopback = 0x00020000;
        private const uint BufferFlagsSilent = 2;
        private const uint BufferFlagsDiscontinuity = 1;
        private static readonly Guid FloatSubtype = new Guid("00000003-0000-0010-8000-00AA00389B71");
        private static readonly Guid PcmSubtype = new Guid("00000001-0000-0010-8000-00AA00389B71");

        public static string Run(int seconds) {
            var enumerator = (IDeviceEnumerator)new DeviceEnumerator();
            IDevice endpoint = null;
            object rawAudio = null;
            object rawCapture = null;
            IntPtr format = IntPtr.Zero;
            try {
                enumerator.GetDefaultAudioEndpoint(0, 1, out endpoint); // eRender, eMultimedia
                endpoint.GetId(out string endpointId);
                var iid = typeof(IAudioClient).GUID;
                endpoint.Activate(ref iid, ClsctxInprocServer, IntPtr.Zero, out rawAudio);
                var audio = (IAudioClient)rawAudio;
                audio.GetMixFormat(out format);

                int tag = (ushort)Marshal.ReadInt16(format, 0);
                int channels = (ushort)Marshal.ReadInt16(format, 2);
                int rate = Marshal.ReadInt32(format, 4);
                int blockAlign = (ushort)Marshal.ReadInt16(format, 12);
                int bits = (ushort)Marshal.ReadInt16(format, 14);
                Guid subtype = Guid.Empty;
                if (tag == 0xfffe && (ushort)Marshal.ReadInt16(format, 16) >= 22)
                    subtype = Marshal.PtrToStructure<Guid>(IntPtr.Add(format, 24));

                bool isFloat = bits == 32 && (tag == 3 || subtype == FloatSubtype);
                bool isPcm16 = bits == 16 && (tag == 1 || subtype == PcmSubtype);
                if ((!isFloat && !isPcm16) || channels == 0 || blockAlign != channels * (bits / 8))
                    throw new NotSupportedException("Loopback probe supports float32 and PCM16 mixes only.");

                audio.Initialize(0, StreamFlagsLoopback, 0, 0, format, IntPtr.Zero);
                iid = typeof(IAudioCaptureClient).GUID;
                audio.GetService(ref iid, out rawCapture);
                var capture = (IAudioCaptureClient)rawCapture;
                long totalFrames = 0;
                int discontinuities = 0;
                double peak = 0;
                double squares = 0;
                audio.Start();
                try {
                    var timer = Stopwatch.StartNew();
                    while (timer.Elapsed.TotalSeconds < seconds) {
                        capture.GetNextPacketSize(out uint available);
                        if (available == 0) {
                            Thread.Sleep(5);
                            continue;
                        }
                        capture.GetBuffer(out IntPtr data, out int frames, out uint flags, out ulong _, out ulong _);
                        try {
                            totalFrames += frames;
                            if ((flags & BufferFlagsDiscontinuity) != 0) discontinuities++;
                            if ((flags & BufferFlagsSilent) != 0) continue;

                            int sampleCount = checked(frames * channels);
                            for (int sample = 0; sample < sampleCount; sample++) {
                                double value = isFloat
                                    ? BitConverter.Int32BitsToSingle(Marshal.ReadInt32(data, sample * 4))
                                    : Marshal.ReadInt16(data, sample * 2) / 32768.0;
                                peak = Math.Max(peak, Math.Abs(value));
                                squares += value * value;
                            }
                        } finally { capture.ReleaseBuffer(frames); }
                    }
                } finally { audio.Stop(); }

                double rms = totalFrames == 0 ? double.NaN : Math.Sqrt(squares / (totalFrames * channels));
                return FormattableString.Invariant($"endpoint={endpointId} rate={rate} channels={channels} frames={totalFrames} peak={peak:F6} rms={rms:F6} discontinuities={discontinuities}");
            } finally {
                if (format != IntPtr.Zero) Marshal.FreeCoTaskMem(format);
                if (rawCapture != null) Marshal.ReleaseComObject(rawCapture);
                if (rawAudio != null) Marshal.ReleaseComObject(rawAudio);
                if (endpoint != null) Marshal.ReleaseComObject(endpoint);
                Marshal.ReleaseComObject(enumerator);
            }
        }
    }
}
