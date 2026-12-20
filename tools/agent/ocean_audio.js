// Original procedural deck ambience. The caller owns the AudioContext and clock.
function createOceanAudio(context, clock=()=>context.currentTime) {
    const c=context, rate=24000, tau=2*Math.PI, sin=Math.sin;
    let seed=0x5ea151e;
    function noise() {
        seed^=seed<<13;seed^=seed>>>17;seed^=seed<<5;
        return seed/2147483648;
    }
    const mono=seconds=>c.createBuffer(1,Math.round(seconds*rate),rate);
    const data=b=>b.getChannelData(0);
    const water=mono(7.85),foam=mono(7.85),air=mono(7.85),rainfall=mono(7.85);
    const diesel=mono(2);
    let rumble=mono(5.4);
    const sea=data(water),froth=data(foam),wind=data(air),drops=data(rainfall);
    const boom=data(rumble),shaft=data(diesel);
    // Turbulence at different length scales. Removing subsonic pressure
    // keeps energy available for the wave fronts and the propeller.
    let low=0,hull=0,wake=0,spray=0,mist=0,hiss=0,ripple=0;
    let gust=0,under=0,press=0,body=0,sub=0,rng=seed;
    for(let i=0;i<sea.length;i++) {
        rng^=rng<<13;rng^=rng>>>17;rng^=rng<<5;
        const n=rng/2147483648;
        low+=.007*(n-low);
        hull+=.025*(n-hull);
        wake+=.066*(n-wake);
        spray+=.17*(n-spray);
        mist+=.41*(n-mist);
        hiss+=.77*(n-hiss);
        ripple+=.0013*(n-ripple);
        under+=.26*((hull-low)+.72*(wake-hull)+.32*(spray-wake)-under);
        gust+=.095*(wake-low-gust);
        sea[i]=under+.026*(mist-spray);
        froth[i]=((spray-wake)+.82*(mist-spray)+.32*(hiss-mist))*(1+12*ripple);
        wind[i]=gust+.021*(spray-wake);
        drops[i]=.15*(hiss-spray)+.033*(n-hiss);
        press+=.044*((hull-low)+.32*(wake-hull)-press);
        body+=.081*(press-body);
        sub+=.019*(body-sub);
        if(i<boom.length)boom[i]=body-sub;
    }
    seed=rng;
    // Droplets ring at different pitches. A few larger drops hit the
    // metalwork through the continuous wash of fine rain.
    for(let i=0;i<drops.length-1200;i+=1+Math.floor((noise()+1)*48)) {
        const deck=noise()>.91;
        const step=tau*(deck?990+noise()*420:2400+noise()*1400)/rate;
        const decay=deck ? .9966 : .985;
        const a=2*decay*Math.cos(step),b=decay*decay,end=deck?1200:280;
        let x=0,y=(deck ? .72 : .42)*noise()*sin(step);
        for(let j=0;j<end;j++) {
            drops[i+j]+=y;
            const prev=y;
            y=a*y-b*x;x=prev;
        }
    }
    // A six-cylinder four-stroke at 720 rpm, with load pulses, rattling
    // overtones and uneven firing. Playback speed follows the throttle.
    const cycle=rate/6, pulse=new Float32Array(cycle), knock=new Float32Array(cycle);
    for(let i=0;i<cycle;i++) {
        const turn=2*tau*i/cycle,fire=turn*3;
        const stroke=.86+.19*sin(turn*.5)+.1*sin(turn*1.5);
        const exhaust=.67*sin(fire)+.71*sin(2*fire+.9)+.34*sin(3*fire)+.17*sin(5*fire+.8);
        pulse[i]=exhaust*stroke+.14*sin(4*turn)+.11*sin(11*turn)+.085*sin(17*turn);
        knock[i]=1+2*Math.max(0,sin(fire-.9))**2;
    }
    for(let i=0;i<shaft.length;i++) {
        const t=i*tau/rate,j=Math.round(i+7*sin(5*t)+4*sin(13*t))%cycle;
        shaft[i]=pulse[j]+knock[j]*(.96*sea[i]+.154*froth[i]);
    }
    // Separate pressure arrivals along the discharge channel. The bright
    // report dies quickly, followed by a low, ragged, several-second roll.
    const envelope=new Float32Array(5401);
    for(let front=0;front<69;front++) {
        const start=Math.floor(4450*(front/69)**1.68);
        const size=.6+.46*noise(), rise=5+front*1.35;
        const length=110+front*6;
        for(let k=0;k<length;k++) {
            envelope[start+k]+=size*Math.min(1,k/rise)*(1-k/length)**2;
        }
    }
    let dc=0;
    for(let i=0;i<boom.length;i++) {
        const ms=i/24,k=ms|0;
        const e=envelope[k]+(envelope[k+1]-envelope[k])*(ms-k);
        const edge=Math.max(0,1-ms/650);
        const x=(boom[i]+edge*edge*(.32*sea[i]+.018*froth[i]))*e/(1+ms*.00063);
        dc+=.008*(x-dc);boom[i]=x-dc;
    }
    // Equal-power loop joins at an offset allow continuous long takes.
    const splice=.08;
    function level(buffer,loop=true) {
        const x=data(buffer),len=x.length;
        if(loop){
            const join=splice*rate;
            for(let i=0;i<join;i++) {
                const f=i/join;
                x[len-join+i]=Math.sqrt(1-f)*x[len-join+i]+Math.sqrt(f)*x[i];
            }
        }
        let energy=0;
        for(let i=0;i<len;i++)energy+=x[i]*x[i];
        const gain=.125*Math.sqrt(len/energy);
        for(let i=0;i<len;i++)x[i]*=gain;
    }
    for(const b of [water,foam,air,rainfall])level(b);
    level(rumble,false);level(diesel,false);

    const bus=c.createGain(),ceiling=c.createWaveShaper();
    const curve=new Float32Array(1025);
    for(let i=0;i<curve.length;i++) {
        const x=i/512-1, a=Math.abs(x);
        curve[i]=a<.5?x:Math.sign(x)*(.5+.32*Math.tanh((a-.5)/.32));
    }
    ceiling.curve=curve;
    bus.connect(ceiling).connect(c.destination);
    bus.gain.setValueAtTime(0,c.currentTime);
    bus.gain.linearRampToValueAtTime(1,c.currentTime+.09);

    // A broad, moving resonance is the wind catching the rigging.
    const wire=c.createBiquadFilter();
    wire.type="bandpass";wire.frequency.value=460;wire.Q.value=3.1;
    const loops=[],events=[];
    function voice(buffer,pitch,pan,gain,at,offset,loop,filter) {
        const src=c.createBufferSource(),amp=c.createGain(),p=c.createStereoPanner();
        src.buffer=buffer;src.loop=loop;
        // The engine already loops over an exact number of turns.
        if(loop&&offset!==0)src.loopStart=splice;
        src.playbackRate.value=pitch;amp.gain.value=gain;p.pan.value=pan;
        if(filter)src.connect(filter).connect(amp);
        else src.connect(amp);
        amp.connect(p).connect(bus);
        src.start(at,offset);
        const v={pitch:src.playbackRate,gain:amp.gain,pan:p.pan,
            end:at+buffer.duration/pitch,release(){
                src.stop();src.disconnect();src.buffer=null;
                amp.disconnect();p.disconnect();
            }};
        (loop?loops:events).push(v);
        return v;
    }
    const loop=(b,p,x,offset,filter)=>voice(b,p,x,0,c.currentTime,offset,true,filter);
    const swell=[loop(water,1,-.69,.2),loop(water,.946,.69,3.8)];
    const wash=[loop(foam,1,-.77,2.1),loop(foam,.953,.77,5.3)];
    const rain=[loop(rainfall,.95,-.85,1.1),loop(rainfall,1.04,.85,6.6)];
    const draft=loop(air,.72,.1,4.4),rig=loop(air,1.25,-.2,.3,wire);
    const engine=loop(diesel,1,0,0),prop=loop(foam,.6,0,3.8);
    function reap(now){
        for(let i=events.length-1;i>=0;i--) {
            if(events[i].end<now)events.splice(i,1)[0].release();
        }
    }
    let stopped=false,last=-1,previousStrike=-10;
    const clamp=(v,max=1)=>Math.min(max,Math.max(0,v||0));
    function update({rain:wet=0,storm=0,speed=0,heave=0,distance=19,pan=0,time=0}={}) {
        const now=clock();
        if(stopped||now-last<.024)return;
        last=now;
        const set=(p,x,s=.19)=>p.setTargetAtTime(x,now,s);
        const w=clamp(storm),r=clamp(wet),t=Number.isFinite(time)?time:now;
        const fall=clamp(-heave/2),lift=clamp(heave/2);
        const gust=.5+.3*sin(t*.71+.82*sin(.31*t))+.2*sin(t*1.54);
        const pass=sin(.86*t+.74*sin(.51*t));
        for(let j=0;j<2;j++) {
            const side=j?1:-1;
            const crest=.5+.35*sin(t*1.12+side*.92+.69*sin(.44*t))+.15*sin(t*2.9+side);
            set(swell[j].gain,(.185+.112*w)*(.69+.69*crest)+.042*lift,.31);
            set(swell[j].pan,side*.67+pass*.24);
            set(swell[j].pitch,.9+j*.047+.15*w+.093*crest,.42);
            set(wash[j].gain,.013+.021*w+(.072+.039*w)*crest*crest+.059*fall,.13);
            set(wash[j].pitch,.78+j*.06+.25*crest+.145*fall,.25);
            set(rain[j].gain,.172*Math.sqrt(r)*(.7+.4*r)*(.84+.23*gust),.16);
        }
        set(draft.gain,(.051+.228*w)*(.75+.5*gust),.42);
        set(draft.pan,.43*sin(.44*t));
        set(draft.pitch,.46+.38*w+.21*gust,.4);
        set(rig.gain,(.011+.156*w)*(.4+.9*gust),.3);
        set(rig.pitch,1.39+.72*w+.39*gust,.55);
        set(rig.pan,-.33*sin(.44*t+.12));
        set(wire.frequency,355+217*w+258*gust,.43);
        const rpm=Math.sqrt(clamp(Math.abs(speed)/6));
        const near=29/(10+clamp(distance,1000));
        set(engine.gain,(.033+.223*rpm)*near*(1+.07*lift),.22);
        set(engine.pitch,.74+.63*rpm+.014*lift+.004*sin(3*t),.39);
        const direction=clamp(pan+1,2)-1;
        set(engine.pan,direction,.081);
        set(prop.pan,.87*direction,.12);
        set(prop.gain,near*rpm*(.038+.066*fall),.15);
        set(prop.pitch,.45+.25*rpm+.31*fall);
        reap(c.currentTime);
    }
    // Camera-relative radians. A return stroke shares the previous roll.
    function thunder(azimuth=0) {
        const now=clock();
        if(stopped||now-previousStrike<1.6)return;
        previousStrike=now;reap(c.currentTime);
        const side=sin(Number.isFinite(azimuth)?azimuth:0);
        const delay=now+.81+.22*noise();
        voice(rumble,.91+.08*noise(),.84*side,.38,delay,0,false);
        voice(rumble,.66+.05*noise(),-.41*side-.17,.20,delay+.31,0,false);
        voice(rumble,.51+.06*noise(),.38*side+.26,.145,delay+.81,0,false);
    }
    function dispose() {
        if(stopped)return;
        stopped=true;
        for(const v of [...loops,...events])v.release();
        loops.length=events.length=0;
        rumble=null;wire.disconnect();bus.disconnect();ceiling.disconnect();
    }
    return {update,thunder,dispose};
}
