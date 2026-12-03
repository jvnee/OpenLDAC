using System;
internal static class CheckOutputSwitching {
    sealed class FakeAudio : IAudioOutputAccess {
        internal AudioDefaults Current=new AudioDefaults("speakers","speakers");
        internal bool Available=true,ChangedWhileSetting;
        internal int Writes;
        public AudioDefaults ReadDefaults(){return Current;}
        public bool TrySetDefaults(AudioDefaults expected,AudioDefaults desired){
            if(ChangedWhileSetting){Current=new AudioDefaults("manual","manual");ChangedWhileSetting=false;}
            if(!Available || !Current.Matches(expected))return false;
            Current=desired;Writes++;return true;
        }
    }
    static void Assert(bool value){if(!value)throw new Exception("Output switching regression.");}
    static void Main(){
        var audio=new FakeAudio();var policy=new OutputSwitching(audio);
        policy.Observe(false,true,"serein","speakers");Assert(audio.Writes==0);
        policy.Observe(true,true,"serein","speakers");Assert(audio.Current.Is("serein") && audio.Writes==1);
        for(int i=0;i<5;i++)policy.Observe(true,true,"serein","speakers");Assert(audio.Writes==1);
        audio.Current=new AudioDefaults("iem","iem");
        for(int i=0;i<5;i++)policy.Observe(true,true,"serein","speakers");Assert(audio.Current.Is("iem") && audio.Writes==1);
        policy.Observe(true,false,"serein","speakers");Assert(audio.Current.Is("iem"));
        policy.Observe(true,true,"serein","speakers");Assert(audio.Current.Is("serein"));
        audio.Available=false;policy.Observe(true,false,"serein","speakers");Assert(audio.Current.Is("serein"));
        audio.Available=true;policy.Observe(true,false,"serein","speakers");Assert(audio.Current.Is("speakers"));
        policy.Observe(true,true,"serein","speakers");policy.Observe(false,true,"serein","speakers");Assert(audio.Current.Is("speakers"));
        audio=new FakeAudio {ChangedWhileSetting=true};policy=new OutputSwitching(audio);
        policy.Observe(true,true,"serein","speakers");Assert(audio.Current.Is("manual") && audio.Writes==0);
        // A failed acquisition must not keep stealing a newly chosen output.
        policy.Observe(true,true,"serein","speakers");Assert(audio.Current.Is("manual") && audio.Writes==0);
        policy.DisabledWithoutOwnership();policy.Observe(true,true,"serein","speakers");Assert(audio.Current.Is("serein") && audio.Writes==1);
        Assert(!WindowsAudioOutputs.ValidId("bad\nendpoint"));Assert(!WindowsAudioOutputs.ValidId(new string('x',1025)));
        Console.WriteLine("Output switching respects opt-in, manual overrides, disappearing fallbacks and reconnects. No Windows output was changed.");
    }
}
