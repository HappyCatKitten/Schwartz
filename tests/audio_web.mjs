// Invoke from a browser user gesture with the renderer,audio SDK. The
// Web Audio graph is disconnected during generated PCM playback.
export async function testAudioPlayer(sdk) {
    function check(ok, text) { if (!ok) throw new Error(text); }
    const canvas = document.createElement("canvas");
    const e = await sdk.createEngine(canvas);
    const sound = new sdk.Sound(e);
    try {
        await sound.toggle();
        const ctx = sound.context;
        sound.gain.disconnect();
        check(ctx.state==="running" && sound.sampleRate===ctx.sampleRate,"No running context");
        const [x,y,z] = e.camera;
        sound.setWalls([{center:[x,y,z-2],size:[4,4,0.3]}]);
        sound.playAt("splash",[x,y,z-4]);
        const ptr=e.api.mix_audio(2048,0);
        const samples=new Float32Array(e.api.memory.buffer,ptr,4096);
        check(samples.every(Number.isFinite) && samples.some(s=>s!==0),"Silent scene block");

        sound.setWalls(null);
        sound.configureMusic(24576,0.5);
        const pcm=Float32Array.from({length:52000},(_,i)=>0.5*Math.sin(i*0.036));
        check(sound.pushMusic(pcm)===24576,"Bad stream capacity");
        sound.setMusicGain(0.7);
        const until=performance.now()+2500;
        while(!sound.musicStats().played && performance.now()<until) {
            await new Promise(resolve=>setTimeout(resolve,12));
            sound.pump();
        }
        const stats=sound.musicStats();
        check(stats.played>0 && stats.played+stats.queued===24576,"No music in scheduled audio");
        check(stats.underruns===0,"Underrun with a full queue");
        sound.finishMusic();
        check(sound.pushMusic(pcm)===0,"Accepted more audio after EOF");
        const rate=ctx.sampleRate;
        e.dispose();
        check(!sound.engine && !sound.context && e.outputs.size===0,"Leaked Web Audio output");
        return {rate,...stats};
    } finally {
        e.dispose();
    }
}
