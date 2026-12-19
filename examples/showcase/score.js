// Original stereo loops. The film and the offline capture share the same
// deterministic synth. No audio device is opened until a listener opts in.
function createScore(name,duration){
    let context,bus,source,cache;
    function render(){
        if(cache)return cache;
        const rate=24000,n=Math.round(duration*rate), left=new Float32Array(n), right=new Float32Array(n);
        const city=name==="rain",sea=name==="surf",period=2*Math.PI;
        let seed=city?0x17edca4:sea?0x321876:0x9ca02;
        function rand(){return (seed=(1664525*seed+1013904223)>>>0)/4294967296}
        const osc=Math.sin;
        function put(i,signal,pan){
            left[i%n]+=signal*(1-pan);
            right[i%n]+=signal*(1+pan);
        }
        // Wind, surf or a pair of roof drains with slow independent filters.
        for(let side of [-.68,.68]){
            let air=0,low=0,last=0;
            for(let i=0;i<n;++i){
                const t=i/rate,x=2*rand()-1;
                const wave=.5+.5*osc(t*period*4/duration+side*.41+1.1*osc(period*t/duration));
                low+=.005*(x-low);
                air+=(.045+wave*(sea?.21:.07))*(x-air);
                const signal=city?.036*(x-.35*last)+.056*air+.41*low:
                    sea?(.36*air+.2*low+wave*.046*x)*(.16+.84*wave*wave):.06*air+.6*low;
                last=x;
                put(i,signal,side);
            }
        }
        function note(time,dur,key,volume,pan,voice){
            const f=440*2**((key-69)/12),p=period*f,offset=Math.floor(time*rate);
            const phase=period*rand(),beats=dur*rate;
            let filtered=0;
            for(let j=0;j<beats;++j){
                const t=j/rate,u=j/beats,w=p*t;
                let signal;
                if(voice===0){
                    const drift=.018*osc(3.2*t+phase);
                    signal=(osc(w+drift+phase)+.52*osc(1.0021*w)+.29*osc(w*2+.32*osc(t*2.7))+
                        .09*osc(3.003*w+phase))*osc(Math.PI*u)**2;
                }else if(voice===1){
                    signal=(osc(w+.35*osc(2.*w)*Math.exp(-4*t))+.37*osc(2.003*w)+.14*osc(4.01*w))*
                        Math.min(1,t*120)*Math.exp(-4.2*u)*(1-u);
                }else if(voice===2){
                    signal=osc(w-6.3*Math.exp(-32*t))*Math.min(t*88,1)*(1-u)**3;
                }else if(voice===3){
                    const x=2*rand()-1;
                    filtered+=.37*(x-filtered);
                    signal=(x-filtered)*Math.min(1,t*350)*(1-u)**5;
                }else if(voice===4){
                    signal=osc(w*(1.-.047*u)+1.4*osc(w*.499))*Math.sin(u*Math.PI)**1.5;
                }else{
                    signal=osc(w*(1.+.26*u)+.07*osc(22*t))*Math.min(t*790,1)*Math.exp(-6*u)*(1-u);
                }
                put(j+offset,volume*signal,pan);
            }
        }
        const chords=city?[[29,41,48,55,56,60],[25,37,48,53,56,60],[32,39,48,53,58,60],[27,39,46,53,55,58]]:
            sea?[[26,38,45,50,53,60],[29,36,45,48,55,60],[24,36,43,50,52,55],[31,38,46,50,57,62]]:
            [[28,40,47,54,55,59],[24,36,47,52,55,62],[31,38,47,50,57,62],[26,38,45,52,54,59]];
        for(let i=0;i<duration/4;i++){
            const start=4*i,chord=chords[i%4];
            for(const [j,key] of chord.entries())
                note(start+.12*j,6.6,key,[.28,.13,.093,.081,.055,.04][j],.38*osc(i+2*j),0);
            if(city){
                for(let b of [0,.5,1.5,2,2.75,3.5])note(start+b,.71,chord[0]+12,b===0?.34:.145,.06,2);
                for(let b of [1,3])note(start+b,.52,56,.109,-.21,3);
                for(let j=0;j<16;j++)if(j%2||rand()>.45)note(start+j/4,.069,73,.027*rand(),.32,3);
                if(i%2===0)note(start+2.35,2.95,chord[1],.08,.61,4);
            }
            const pattern=city?[0,1.5,2.75,3.25]:[.5,2,3.5];
            for(const [j,t] of pattern.entries()){
                if(j>0 && rand()<.25)continue;
                const key=chord[2+(i*3+j)%4]+12+(i>3?12:0);
                note(start+t,city?2.45:3.85,key,(city?.075:.097)*(1-.14*j),rand()-.5,1);
            }
            if(!city && !sea && i%3===0){
                for(let j=0;j<3;j++)note(start+.27*j+.34,.23,87+rand()*3,.031,.75,5);
            }
        }
        if(city)for(let k=0;k<415;k++)note(rand()*duration,.04+rand()*.16,72+23*rand(),.028*rand(),rand()*1.78-.89,5);
        // Circular cross-delays leave the reverb tails intact at the loop.
        for(let seconds of [.091,.143,.317,.437,.75,1.125]){
            const shift=Math.floor(rate*seconds);
            const l=left.slice(),r=right.slice();
            for(let i=0;i<n;i++){
                left[(i+shift)%n]+=r[i]*.167;
                right[(i+shift)%n]+=l[i]*.157;
            }
        }
        for(const channel of [left,right])for(let i=0;i<n;i++)
            channel[i]=.79*Math.tanh(channel[i]*.85);
        return cache={rate,left,right};
    }
    function set(enabled,at){
        if(!context && !enabled)return;
        if(!context){
            context=new AudioContext();
            bus=context.createGain();
            bus.gain.value=0;
            bus.connect(context.destination);
        }
        const now=context.currentTime;
        bus.gain.setTargetAtTime(enabled?.78:0,now,.04);
        if(source){
            source.stop(now+(enabled?0:.18));
            source=null;
        }
        if(!enabled)return;
        context.resume().catch(()=>{});
        const {rate,left,right}=render();
        const buffer=context.createBuffer(2,left.length,rate);
        buffer.copyToChannel(left,0);buffer.copyToChannel(right,1);
        source=context.createBufferSource();source.buffer=buffer;source.loop=true;
        source.connect(bus);source.start(0,at%duration);
    }
    return {set,render,dispose(){source?.stop();context?.close();cache=null}};
}
