using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Threading;
using System.Threading.Tasks;

// Sony's control channel is separate from A2DP. It never changes pairing or audio routing.
internal static class SonyControl {
    internal sealed class State {
        internal int Mode, Level;
        internal byte[] Parameter;
    }
    static readonly SemaphoreSlim Gate = new SemaphoreSlim(1,1);
    internal static Task<State> Read(string identity) { return Run(identity,null); }
    internal static Task<State> Set(string identity,int mode) {
        if(mode<0 || mode>2) throw new ArgumentOutOfRangeException("mode");
        return Run(identity,mode);
    }
    static async Task<State> Run(string identity,int? mode) {
        string address=HeadphoneBattery.Address(identity);
        if(address==null) throw new InvalidOperationException("Select a paired Sony headset first.");
        if(!await Gate.WaitAsync(0)) throw new InvalidOperationException("Headphone controls are busy. Try again shortly.");
        try {
            return await Task.Run(() => {
                using(var link=new Link(address)) {
                    link.Exchange(new byte[] {0,0},p=>p.Length==8 && p[0]==1);
                    State current=null;
                    foreach(byte kind in new byte[] {0x17,0x15}) {
                        try { current=Parse(link.Exchange(new byte[] {0x66,kind},p=>p.Length>=2 && p[0]==0x67 && p[1]==kind)); }
                        catch(TimeoutException) { }
                        if(current!=null)break;
                    }
                    if(current==null) throw new InvalidOperationException("This headset did not report supported Sony noise controls.");
                    if(!mode.HasValue)return current;
                    byte[] update=SetParameter(current,mode.Value);
                    link.Exchange(update,null);
                    var confirmed=Parse(link.Exchange(new byte[] {0x66,current.Parameter[1]},p=>p.Length>=2 && p[0]==0x67 && p[1]==current.Parameter[1]));
                    if(confirmed==null || confirmed.Mode!=mode.Value) throw new InvalidOperationException("The headphones did not confirm the requested mode.");
                    return confirmed;
                }
            });
        } finally {Gate.Release();}
    }
    internal static State Parse(byte[] payload) {
        if(payload==null || (payload.Length!=7 && payload.Length!=8) || (payload[0]!=0x67 && payload[0]!=0x69) || payload[2]!=1 || payload[3]>1 || payload[4]>1) return null;
        if((payload[1]==0x17 && payload.Length!=7) || (payload[1]==0x15 && payload.Length!=8) || (payload[1]!=0x17 && payload[1]!=0x15)) return null;
        if(payload[payload.Length-1]>20 || payload[payload.Length-2]>1)return null;
        return new State { Mode=payload[3]==0 ? 0 : payload[4]==1 ? 2 : 1, Level=payload[payload.Length-1], Parameter=(byte[])payload.Clone() };
    }
    internal static byte[] SetParameter(State state,int mode) {
        if(state==null || Parse(state.Parameter)==null || mode<0 || mode>2)throw new ArgumentException("Unsupported Sony noise-control state.");
        var payload=(byte[])state.Parameter.Clone();payload[0]=0x68;
        payload[3]=(byte)(mode==0 ? 0 : 1);payload[4]=(byte)(mode==2 ? 1 : 0);
        return payload;
    }
    internal static byte[] Frame(byte type,byte sequence,byte[] payload) {
        if(sequence>1 || payload.Length>1024)throw new ArgumentException("Invalid headphone control frame.");
        var body=new List<byte> {type,sequence,0,0,(byte)(payload.Length>>8),(byte)payload.Length};body.AddRange(payload);
        int sum=0;foreach(byte value in body)sum+=value;body.Add((byte)sum);
        var frame=new List<byte> {0x3e};
        foreach(byte value in body) {if(value>=0x3c && value<=0x3e){frame.Add(0x3d);frame.Add((byte)(value&0xef));}else frame.Add(value);}
        frame.Add(0x3c);return frame.ToArray();
    }
    internal static byte[] Unframe(byte[] body) {
        if(body==null || body.Length<7 || body.Length>1031 || body[1]>1 || body[2]!=0 || body[3]!=0)return null;
        int length=(body[4]<<8)|body[5];if(length!=body.Length-7)return null;
        int sum=0;for(int i=0;i<body.Length-1;i++)sum+=body[i];if((byte)sum!=body[body.Length-1])return null;
        var payload=new byte[length];Array.Copy(body,6,payload,0,length);return payload;
    }
    sealed class Link : IDisposable {
        readonly Socket socket;
        readonly Queue<byte[]> frames=new Queue<byte[]>();
        readonly List<byte> body=new List<byte>();
        bool receiving,escaped;
        byte sequence;
        internal Link(string address) {
            socket=new Socket((AddressFamily)32,SocketType.Stream,(ProtocolType)3);
            try {
                var pending=socket.BeginConnect(new BluetoothEndpoint(address),null,null);
                using(var wait=pending.AsyncWaitHandle) {if(!wait.WaitOne(5000))throw new TimeoutException("Sony control connection timed out.");}
                socket.EndConnect(pending);socket.ReceiveTimeout=500;socket.SendTimeout=1500;
            } catch {socket.Dispose();throw;}
        }
        void Send(byte[] bytes) {int offset=0;while(offset<bytes.Length){int count=socket.Send(bytes,offset,bytes.Length-offset,SocketFlags.None);if(count<=0)throw new IOException("Headphone control connection closed.");offset+=count;}}
        internal byte[] Exchange(byte[] payload,Func<byte[],bool> match) {
            Send(Frame(0x0c,sequence,payload));var deadline=Stopwatch.StartNew();bool ack=false;byte[] reply=null;
            while(deadline.ElapsedMilliseconds<3500) {
                if(frames.Count==0) {
                    var input=new byte[512];int count;
                    try {count=socket.Receive(input);}catch(SocketException error){if(error.SocketErrorCode==SocketError.TimedOut)continue;throw;}
                    if(count==0)throw new IOException("Headphone control connection closed.");
                    for(int i=0;i<count;i++) {
                        byte value=input[i];
                        if(value==0x3e){body.Clear();receiving=true;escaped=false;continue;}
                        if(!receiving)continue;
                        if(value==0x3c){receiving=false;if(Unframe(body.ToArray())!=null){if(frames.Count>=32)throw new IOException("Too many headphone control messages.");frames.Enqueue(body.ToArray());}continue;}
                        if(escaped){body.Add((byte)(value|0x10));escaped=false;}else if(value==0x3d)escaped=true;else body.Add(value);
                        if(body.Count>1031){body.Clear();receiving=false;}
                    }
                }
                while(frames.Count>0) {
                    var frame=frames.Dequeue();var data=Unframe(frame);
                    if(frame[0]==1 && data.Length==0){sequence=frame[1];ack=true;}
                    else if(frame[0]==0x0c){Send(Frame(1,(byte)(1-frame[1]),new byte[0]));if(match!=null && match(data))reply=data;}
                }
                if(ack && (match==null || reply!=null))return reply;
            }
            throw new TimeoutException("The headphones did not answer the Sony control request.");
        }
        public void Dispose(){socket.Dispose();}
    }
    sealed class BluetoothEndpoint : EndPoint {
        readonly ulong address;
        internal BluetoothEndpoint(string value){address=ulong.Parse(value,NumberStyles.HexNumber,CultureInfo.InvariantCulture);}
        public override AddressFamily AddressFamily {get{return (AddressFamily)32;}}
        public override SocketAddress Serialize() {
            var target=new SocketAddress(AddressFamily,30);
            var peer=BitConverter.GetBytes(address);for(int i=0;i<8;i++)target[2+i]=peer[i];
            var service=new Guid("956c7b26-d49a-4ba8-b03f-b17d393cb6e2").ToByteArray();for(int i=0;i<16;i++)target[10+i]=service[i];
            return target;
        }
        public override EndPoint Create(SocketAddress address){return this;}
    }
}
