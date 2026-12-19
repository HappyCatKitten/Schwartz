// The Web Audio host schedules stereo blocks from the shared Rust mixer.
class Sound extends MixerControls {
    constructor(engine) {
        super();
        this.engine=engine;
        engine.outputs.add(this);
        this.context=null;
        this.enabled=false;
        this.at=0;
        this.events=0;
    }
    get api() {
        if(!this.engine) throw new Error("Audio output has been disposed.");
        if(!this.context) throw new Error("Activate sound from a user gesture with await sound.toggle().");
        return this.engine.api;
    }
    get sampleRate() {
        if(!this.context) throw new Error("No active audio context.");
        return this.context.sampleRate;
    }
    dispose() {
        if(this.context) this.engine.api.mixer_music_stop();
        this.engine?.outputs.delete(this);
        this.enabled=false;
        this.engine=null;
        if(this.context&&this.context.state!=="closed")this.context.close().catch(()=>{});
        this.context=null;
    }
    async toggle() {
        if(!this.engine)throw new Error("Audio output has been disposed.");
        if (!this.context) {
            this.context=new AudioContext({latencyHint:"interactive"});
            this.gain=this.context.createGain();
            this.gain.gain.value=0;
            this.gain.connect(this.context.destination);
            this.engine.api.mixer_init(this.context.sampleRate);
        }
        await this.context.resume();
        this.enabled=!this.enabled;
        this.gain.gain.setTargetAtTime(this.enabled?0.83:0,this.context.currentTime,0.023);
        this.pump();
    }
    pump() {
        if(!this.enabled || this.context.state!=="running") return;
        const ctx=this.context;
        const samples=2048;
        if(!this.paused)this.events|=this.engine.stats[52];
        if(this.at<ctx.currentTime) this.at=ctx.currentTime+0.009;
        while(this.at<ctx.currentTime+0.073) {
            const block=ctx.createBuffer(2,samples,ctx.sampleRate);
            const ptr=this.engine.api.mix_audio(samples,this.events);
            const src=new Float32Array(this.engine.api.memory.buffer,ptr,samples*2);
            this.events=0;
            const left=block.getChannelData(0),right=block.getChannelData(1);
            for(let i=0;i<samples;i++){left[i]=src[2*i];right[i]=src[2*i+1];}
            const node=ctx.createBufferSource();
            node.buffer=block;
            node.connect(this.gain);
            node.start(this.at);
            this.at+=samples/ctx.sampleRate;
        }
    }
}
