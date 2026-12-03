using System;
using System.Threading.Tasks;

// The controller owns only its trial settings. A manual edit or device change ends ownership.
internal sealed class StabilityTuner {
    readonly Func<PlaybackControlReply> read;
    readonly Func<PlaybackPreferences,Task<bool>> apply;
    PlaybackPreferences original,trial;
    ulong device;
    DateTime started,lastMeasurement;
    int windows,interruptions;
    bool busy,accepted,elapsed;
    internal bool Active { get { return trial!=null && !accepted; } }
    internal bool CanUndo { get { return original!=null && trial!=null; } }
    internal bool Busy { get { return busy; } }
    internal bool CanConfirm { get { return Active && windows>=6 && elapsed; } }
    internal string Status { get; private set; }
    internal StabilityTuner(Func<PlaybackControlReply> read,Func<PlaybackPreferences,Task<bool>> apply){this.read=read;this.apply=apply;Status="Try a more forgiving setting, listen, then keep it or undo.";}
    internal static bool Same(PlaybackPreferences a,PlaybackPreferences b){
        return a!=null && b!=null && a.Mode==b.Mode && a.Latency==b.Latency && a.Enabled==b.Enabled && a.Depth==b.Depth && a.Rate==b.Rate && a.Comparison==b.Comparison && a.Codec==b.Codec && a.Bitpool==b.Bitpool && a.SbcOverride==b.SbcOverride;
    }
    bool Owned(PlaybackControlReply current){return current!=null && current.Available && current.Key==device && Same(current.Preferences,trial);}
    internal async Task Begin(DateTime now){
        if(busy || Active)return;
        var current=read();
        if(current==null || !current.Available || current.Key==0 || !current.Preferences.Enabled){Status="Start playback before running a trial.";return;}
        var next=current.Preferences.Copy();
        if(next.Latency!=0){next.Latency=0;Status="Trying Stable buffering. A short reconnect is expected.";}
        else if(next.IsLdac && next.Mode!=3){next.Mode=next.Mode==2 ? (byte)3 : (byte)2;Status=next.Mode==2 ? "Trying Balanced LDAC quality." : "Trying Low LDAC quality.";}
        else if((next.Codec==1 || next.Codec==2) && (next.Bitpool==0 || next.Bitpool>27)){next.Bitpool=27;Status="Trying SBC bitpool 27 within the receiver’s reported limit.";}
        else {Status="These settings already use the most forgiving trial offered here. Open Diagnostics to check the connection.";return;}
        var before=current.Preferences.Copy();ulong key=current.Key;
        busy=true;
        try{
            // Recheck before writing; the async caller may have refreshed device state.
            current=read();
            if(!current.Available || current.Key!=key || !Same(current.Preferences,before)){Status="Playback settings changed. Start a new trial when ready.";return;}
            original=before;trial=next;device=key;started=now;lastMeasurement=DateTime.MinValue;windows=0;interruptions=0;accepted=false;elapsed=false;
            if(!await apply(next)){current=read();if(current!=null && current.Available && !Owned(current))Forget();Status="The trial could not be confirmed. Check playback status; use Undo if available.";return;}
            current=read();
            if(!current.Available){Status="Waiting for the service to confirm the trial. Undo is retained.";return;}
            if(current.Key!=key || !Same(current.Preferences,next)){Forget();Status="Playback changed before the trial started. No further settings will be applied.";return;}
            original=before;trial=next;device=key;started=now;lastMeasurement=DateTime.MinValue;windows=0;interruptions=0;accepted=false;elapsed=false;
            Status="Listen for at least 30 seconds. Waiting for fresh playback measurements…";
        }catch(Exception){current=read();if(current!=null && current.Available && !Owned(current))Forget();Status="Could not confirm the trial. Use Undo if available, or check playback status.";}
        finally{busy=false;}
    }
    internal void Observe(PlaybackStatus sample,DateTime now){
        if(!CanUndo || busy)return;
        var current=read();
        if(current==null || !current.Available){Status="Waiting for the playback service. Undo will be checked when it is available again.";return;}
        if(!Owned(current)){Forget();Status="Playback settings changed outside the trial. Your current choice takes priority.";return;}
        if(accepted)return;
        if(sample==null || !sample.Current(now) || sample.MeasuredAt<started.AddSeconds(6) || sample.MeasuredAt<=lastMeasurement)return;
        lastMeasurement=sample.MeasuredAt;windows++;elapsed=now-started>=TimeSpan.FromSeconds(30);
        if(sample.Underruns>0 || sample.ClockResets>0)interruptions++;
        Status=CanConfirm ? (interruptions==0 ? "The recent buffer measurements are clean. How did it sound?" : "Some buffer interruptions were measured. Keep this only if it sounds better.") : "Listening trial · "+windows+" of 6 fresh measurement windows. Keep music playing.";
    }
    internal void Keep(){if(!busy && CanConfirm && Owned(read())){accepted=true;Status="Kept for these headphones. You can still undo this trial.";}}
    internal async Task Undo(){
        if(busy || !CanUndo)return;
        var current=read();
        if(current==null || !current.Available){Status="The playback service is unavailable. Undo is still available when it returns.";return;}
        if(!Owned(current)){Forget();Status="Your newer settings were kept. Undo did not overwrite them.";return;}
        busy=true;
        try{
            var restore=original.Copy();
            if(await apply(restore)){Forget();Status="Restored your settings from before the trial.";}
            else Status="Could not restore the previous settings. Undo is still available; check playback status and retry.";
        }catch(Exception){Status="Could not restore the previous settings. Undo is still available.";}
        finally{busy=false;}
    }
    void Forget(){original=null;trial=null;accepted=false;}
}
