using System;
using System.Threading.Tasks;

internal static class StabilityTunerChecks {
    static void Assert(bool value){if(!value)throw new Exception("Stability trial regression.");}
    internal static void Run(){
        var current=new PlaybackControlReply{Available=true,Key=17,Preferences=new PlaybackPreferences{Latency=2,Mode=1}};
        bool fail=false;int writes=0;
        var tuner=new StabilityTuner(()=>current,value=>{writes++;if(fail)return Task.FromResult(false);current.Preferences=value.Copy();return Task.FromResult(true);});
        var now=new DateTime(2026,12,3,0,0,0,DateTimeKind.Utc);
        tuner.Begin(now).GetAwaiter().GetResult();Assert(tuner.Active && current.Preferences.Latency==0 && current.Preferences.Mode==1);
        for(int n=0;n<6;n++)tuner.Observe(new PlaybackStatus{ServiceRunning=true,Kbps=990,MeasuredAt=now.AddSeconds(6+n*3),Underruns=0,ClockResets=0},now.AddSeconds(6+n*3));
        Assert(!tuner.CanConfirm); // Six fast windows alone do not satisfy the listening period.
        tuner.Observe(new PlaybackStatus{ServiceRunning=true,Kbps=990,MeasuredAt=now.AddSeconds(30),Underruns=0,ClockResets=0},now.AddSeconds(30));
        Assert(tuner.CanConfirm);tuner.Keep();Assert(!tuner.Active && tuner.CanUndo);
        current.Available=false;tuner.Observe(new PlaybackStatus(),now);tuner.Undo().GetAwaiter().GetResult();Assert(tuner.CanUndo);current.Available=true;
        fail=true;tuner.Undo().GetAwaiter().GetResult();Assert(tuner.CanUndo);
        fail=false;tuner.Undo().GetAwaiter().GetResult();Assert(!tuner.CanUndo && current.Preferences.Latency==2);
        tuner.Begin(now).GetAwaiter().GetResult();current.Preferences.Mode=3;int before=writes;
        tuner.Undo().GetAwaiter().GetResult();Assert(!tuner.CanUndo && writes==before && current.Preferences.Mode==3);
        tuner.Begin(now).GetAwaiter().GetResult();current.Key=18;
        tuner.Observe(new PlaybackStatus(),now);Assert(!tuner.CanUndo);before=writes;tuner.Undo().GetAwaiter().GetResult();Assert(writes==before);
        current.Preferences.Latency=0;current.Preferences.Mode=2;
        tuner.Begin(now).GetAwaiter().GetResult();Assert(current.Preferences.Mode==3 && current.Preferences.Latency==0);
        tuner.Undo().GetAwaiter().GetResult();Assert(current.Preferences.Mode==2);
        current.Preferences.Mode=1;tuner.Begin(now).GetAwaiter().GetResult();
        for(int n=0;n<9;n++)tuner.Observe(new PlaybackStatus{ServiceRunning=true,Kbps=660,MeasuredAt=now.AddSeconds(6+n*3),Underruns=0,ClockResets=0},now.AddSeconds(6+n*3));
        tuner.Keep();Assert(!tuner.Active && tuner.CanUndo && current.Preferences.Mode==2);
        tuner.Begin(now.AddSeconds(40)).GetAwaiter().GetResult();Assert(tuner.Active && current.Preferences.Mode==3);
        tuner.Undo().GetAwaiter().GetResult();Assert(current.Preferences.Mode==2);
        Console.WriteLine("Stability trials isolate one change, require fresh listening windows, preserve manual/device changes and retain failed undo for retry. No playback setting was changed.");
    }
}
