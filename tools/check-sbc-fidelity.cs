using System;
using System.IO;
using System.Runtime.InteropServices;
public static class SbcFidelity {
 [DllImport("kernel32",CharSet=CharSet.Unicode,SetLastError=true)] static extern IntPtr LoadLibrary(string p);
 [DllImport("kernel32",CharSet=CharSet.Ansi)] static extern IntPtr GetProcAddress(IntPtr m,string n);
 [DllImport("kernel32")] static extern bool FreeLibrary(IntPtr m);
 [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate IntPtr Create();
 [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate void Destroy(IntPtr p);
 [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int Encode(IntPtr c,int m,int p,int b,int s,int a,short[] l,short[] r,uint n,byte[] o,uint z);
 public static void Run(string dll,string output) {
  var mod=LoadLibrary(dll);if(mod==IntPtr.Zero)throw new Exception("DLL load failed");
  var create=(Create)Marshal.GetDelegateForFunctionPointer(GetProcAddress(mod,"openldac_sbc_create"),typeof(Create));
  var destroy=(Destroy)Marshal.GetDelegateForFunctionPointer(GetProcAddress(mod,"openldac_sbc_destroy"),typeof(Destroy));
  var encode=(Encode)Marshal.GetDelegateForFunctionPointer(GetProcAddress(mod,"openldac_sbc_encode_v2"),typeof(Encode));
  int[] modes={1,1,3,2};int[] pools={27,38,51,51};
  try {for(int test=0;test<4;test++) {var ctx=create();try {using(var f=File.Create(Path.Combine(output,"mode"+modes[test]+"-pool"+pools[test]+".sbc"))){
   short[] l=new short[128],r=new short[128];byte[] data=new byte[1024];
   for(int frame=0;frame<750;frame++) {for(int i=0;i<128;i++){double t=(frame*128+i)/48000.0;l[i]=(short)(2000*Math.Sin(2*Math.PI*440*t));r[i]=(short)(2000*Math.Sin(2*Math.PI*997*t));}
    int bytes=encode(ctx,modes[test],pools[test],16,8,0,l,r,128,data,(uint)data.Length);if(bytes<0)throw new Exception("Encode failed");f.Write(data,0,bytes);
   }
  }}finally{destroy(ctx);}}}finally{FreeLibrary(mod);}
 }
 public static void Verify(string path) {
  byte[] bytes=File.ReadAllBytes(path);if(bytes.Length!=96000*4)throw new Exception("Decoded sample count differs from the two-second input");
  for(int channel=0;channel<2;channel++) {
   double sine=0,cosine=0,power=0,crossSin=0,crossCos=0;int count=48000;double frequency=channel==0?440:997,other=channel==0?997:440;
   for(int i=0;i<count;i++) {int index=i+24000;double sample=BitConverter.ToInt16(bytes,index*4+channel*2);double t=index/48000.0;
    sine+=sample*Math.Sin(2*Math.PI*frequency*t);cosine+=sample*Math.Cos(2*Math.PI*frequency*t);power+=sample*sample;
    crossSin+=sample*Math.Sin(2*Math.PI*other*t);crossCos+=sample*Math.Cos(2*Math.PI*other*t);
   }
   double amplitude=2*Math.Sqrt(sine*sine+cosine*cosine)/count;
   double ratio=2*(sine*sine+cosine*cosine)/(count*power);
   double leakage=Math.Sqrt(crossSin*crossSin+crossCos*crossCos)/Math.Sqrt(sine*sine+cosine*cosine);
   Console.WriteLine(Path.GetFileName(path)+" channel="+channel+" amplitude="+amplitude.ToString("F2")+" tone_fraction="+ratio.ToString("F5")+" leakage="+leakage.ToString("F5"));
   if(double.IsNaN(ratio)||amplitude<1800||amplitude>2200||ratio<0.95||leakage>0.03)throw new Exception("SBC fidelity or channel isolation failed");
  }
 }}
