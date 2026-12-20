'use strict';

// Compiled on the browser side by Playwright. No toolkit code is linked into
// a shipping build. Only public SDK methods are needed for normal captures.
module.exports = function configure(r) {
    const {engine:e,scene} = window.schwartz;
    const ocean=window.schwartz.ocean, gameplay=window.schwartz.gameplay;
    const d = e.device, gl = d.gl;
    const modes = {beauty:0, albedo:1, normals:2, ao:3, indirect:4, depth:5, sun:6, material:7, wireframe:1};
    const check = (v,reason)=>{if(!v) throw Error(reason)};
    const vector = v=>Array.isArray(v) && v.length===3 && v.every(Number.isFinite);
    const delta = (a,b)=>a.map((v,i)=>v-b[i]);
    const round = x=>Math.round(x*10000)/10000;
    const wait = ms=>new Promise(resolve=>setTimeout(resolve,ms));
    const sync = ()=>gl.readPixels(0,0,1,1,gl.RGBA,gl.UNSIGNED_BYTE,new Uint8Array(4));
    const valid = ()=>{
        const code = gl.getError();
        check(!gl.isContextLost() && !code,'Graphics error '+code+' on '+d.name);
        check(e.stats.every(Number.isFinite),'Non-finite telemetry.');
    };
    check(Object.hasOwn(modes,r.view),'Unknown view '+r.view);
    e.canvas.width=r.width;
    e.canvas.height=r.height;
    e.debug=modes[r.view];
    e.reset=true;
    if(e.debug) e.taa=false;
    if(r.light!=='scene') {
        // Keep authored local lights, change sun, sky and exposure together.
        Object.assign(e.settings,r.light==='day'
            ? {2:39,3:37,4:7.8,5:1,6:1.55,12:.1,29:.24}
            : {2:-48,3:-9,4:0,5:0,6:.7,12:.7,29:.17});
        e.updateSettings();
    }
    const focus=r.focus==null ? scene : scene.actors.find(x=>x.name===r.focus);
    check(focus,'Unknown focus actor '+r.focus);
    check(!(r.focus && r.camera==='scene'),'Use the orbit camera for a named focus.');
    const [lo,hi]=focus.bounds;
    check(vector(lo)&&vector(hi)&&hi.every((x,i)=>x>=lo[i]),'Invalid scene bounds.');
    const center=lo.map((x,i)=>(x+hi[i])/2);
    const extent=delta(hi,lo).map(s=>s/2);
    const sceneCamera=e.camera.slice();
    const fov=44, tilt=r.elevation*Math.PI/180;
    // Fit a cylinder containing the entire bounds at every azimuth. Flat
    // stages need far less headroom than a bounding sphere would imply.
    const radius=Math.max(.15,Math.hypot(extent[0],extent[2]));
    const ty=Math.tan(fov*Math.PI/360), tx=ty*r.width/r.height;
    const distance=Math.max(
        radius*Math.hypot(1.11/tx,Math.cos(tilt))+extent[1]*Math.abs(Math.sin(tilt)),
        radius*(Math.cos(tilt)+1.11*Math.abs(Math.sin(tilt))/ty)+
            extent[1]*(Math.abs(Math.sin(tilt))+1.11*Math.cos(tilt)/ty));
    const aim=(eye,target,vfov)=>{
        const [x,y,z]=delta(target,eye);
        check(Math.hypot(x,y,z)>.0001,'The camera and target coincide.');
        return [...eye,Math.atan2(x,-z),Math.atan2(y,Math.hypot(x,z)),vfov];
    };
    const orbit=t=>{
        if(r.camera==='scene') return sceneCamera.slice();
        const a=t*Math.PI*2;
        const horizontal=distance*Math.cos(tilt);
        return aim([center[0]+horizontal*Math.sin(a),center[1]+distance*Math.sin(tilt),
            center[2]+horizontal*Math.cos(a)],center,fov);
    };
    function pathEvaluator(path) {
        if(path==null) return t=>orbit(t/r.seconds);
        check(Array.isArray(path)&&path.length>=2&&path.length<=512,'Use 2–512 camera keyframes.');
        const keys=path.map((k,i)=>{
            check(k && Object.keys(k).every(f=>['time','position','target','fov'].includes(f))
                && vector(k.position)&&vector(k.target)&&Number.isFinite(k.time)&&k.time>=0
                && (!i||k.time>path[i-1].time),'Invalid camera keyframe '+i);
            const angle=k.fov??fov;
            check(Number.isFinite(angle)&&angle>=15&&angle<=110,'FoV must be 15–110 degrees.');
            return {time:k.time,value:[...k.position,...k.target,angle]};
        });
        check(keys[0].time===0&&Math.abs(keys.at(-1).time-r.seconds)<.00001,
            'Start the camera path at time 0 and end it at --seconds.');
        // Monotone cubic Hermite interpolation at uneven key times. Turnarounds
        // get a zero slope and held segments cannot overshoot their endpoints.
        const slopes=keys.map(({value},i)=>value.map((_,j)=>{
            if(!i||i===keys.length-1) return 0;
            const rate=k=>(keys[k+1].value[j]-keys[k].value[j])/(keys[k+1].time-keys[k].time);
            const a=rate(i-1),b=rate(i);
            return a*b>0?2*a*b/(a+b):0;
        }));
        return time=>{
            const i=keys.findIndex(k=>k.time>=time);
            const index=i<0?keys.length-2:Math.max(0,i-1);
            const a=keys[index],b=keys[index+1],dt=b.time-a.time;
            const t=Math.min(1,Math.max(0,(time-a.time)/dt));
            const point=a.value.map((x,j)=>x+(b.value[j]-x)*t*t*(3-2*t)+
                t*(1-t)*dt*((1-t)*slopes[index][j]-t*slopes[index+1][j]));
            return aim(point.slice(0,3),point.slice(3,6),point[6]);
        };
    }
    const pose=r.mode==='record'?pathEvaluator(r.path):null;
    function png() {
        valid();
        const encoded=e.canvas.toDataURL('image/png').split(',')[1];
        check(encoded,'Empty frame. Reduce capture dimensions.');
        return encoded;
    }
    function still(i) {
        e.camera=orbit(i/r.angles);
        e.reset=true;
        if(r.view==='wireframe') window.traceAgent.wireframe();
        else for(let j=0;j<(e.taa?12:1);j++) e.draw(0);
        const s=e.stats;
        return {png:png(),camera:e.camera.map(round),triangles:s[4],visible:s[2],draws:s[0]};
    }
    function movie(i,total) {
        const time=r.path && total>1 ? r.seconds*i/(total-1) : i/r.fps;
        e.camera=pose(time);
        const dt=i?1/r.fps:0;
        // Keep a user-authored path in world coordinates. A default orbit
        // tracks the boat as the simulation advances under engine power.
        if(ocean) {
            ocean.step(dt,1,0);
            if(!r.path) for(let j=0;j<3;j++) e.camera[j]+=ocean.boat.position[j]-ocean.start[j];
        }
        if(r.view==='wireframe') window.traceAgent.wireframe(dt);
        else e.draw(dt);
        if(!i && e.taa) for(let j=0;j<7;j++) e.draw(0);
        return png();
    }

    async function benchmark() {
        check(typeof e.startProfile==='function','Compile the profiling module for a benchmark.');
        e.camera=orbit(0);
        for(let i=0;i<8;i++) e.draw(0);
        sync();
        valid();
        e.startProfile({capacity:r.frames,gpu:true});
        const start=performance.now();
        // Wait on a real pixel every eight frames. Browser GL calls return
        // before GPU completion, so timing a JS loop alone overstates FPS.
        for(let i=0;i<r.frames;i++) {
            e.camera=orbit(i/r.frames);
            if(ocean){
                ocean.step(1/60,1,0);
                for(let j=0;j<3;j++) e.camera[j]+=ocean.boat.position[j]-ocean.start[j];
            }
            e.draw(1/60);
            if((i+1)%8===0 && i!==r.frames-1) {
                sync();
                await wait(0);
            }
        }
        sync();
        const duration=performance.now()-start;
        valid();
        for(let i=0;i<15 && e.profileReport().gpu.pending;i++) await wait(5);
        const {metrics,gpu,samples}=e.stopProfile();
        check(duration>0,'Timing resolution too low. Increase the frame count.');
        const fps=r.frames*1000/duration;
        e.camera=orbit(0);
        e.reset=true;
        const costs=await window.traceAgent.costs();
        valid();
        return {frames:r.frames,fps:round(fps),targetFps:r.targetFps??null,
            passed:r.targetFps==null || fps>=r.targetFps,wallMs:round(duration),
            timing:'Unpaced throughput, 8 warmup draws, readback every 8 frames and at end',
            frameTimes:samples.map(s=>({cpuMs:s.cpu_ms,gpuMs:s.gpu_ms})),
            resources:e.resources(),metrics,gpu,...costs};
    }
    function gameState() {
        if(ocean) {
            const b=ocean.boat,[x,y,z]=b.position;
            return {x,y,z,yaw:b.heading,pitch:b.pitch,roll:b.roll,speed:b.speed,
                elapsed:ocean.time,grounded:ocean.grounded,playing:true,
                depth:ocean.sample(x,z).depth,weather:ocean.preset};
        }
        const s=e.stats;
        return {x:s[8],y:s[9],z:s[10],yaw:s[11],pitch:s[12],playing:!!s[15],
            collected:s[48],total:s[49],won:!!s[50],nearSwitch:s[51],events:s[52],
            elapsed:s[53],thrown:s[54],flying:!!s[55],grounded:!!s[56],swimming:!!s[57],
            speed:s[58],contacts:s[59],movingBodies:s[60],goal:!!s[61],feet:s[62]};
    }
    // Resolve only the requested bodies. Large scenes have thousands of
    // colliders, and emitting all their transforms every step is unnecessary.
    function physicsChecks(state,spec,counts) {
        // With active handlers we drain every frame. Preserve the step's counts.
        const overlaps=counts??e.chaos?.drainOverlaps?.();
        for(const key of Object.keys(spec)) {
            const transition=/^(beginOverlap|endOverlap)\.(.+)\/(.+)$/.exec(key);
            if(transition||key==="droppedOverlaps"){
                check(overlaps,"Missing collision event stream");
                if(!transition)state[key]=overlaps.dropped;
                else if(counts)state[key]=counts.edges.get(key)??0;
                else{
                    const type=transition[1]==="beginOverlap"?"BeginOverlap":"EndOverlap";
                    state[key]=overlaps.events.filter(event=>event.type===type&&
                        event.trigger===transition[2]&&event.body===transition[3]).length;
                }
                continue;
            }
            const match=/^body\.(.+)\.(x|y|z|speed|sleeping|enabled|simulating)$/.exec(key);
            const overlap=/^overlap\.(.+)\/(.+)$/.exec(key);
            if(overlap){
                check(e.chaos?.overlapping,'Missing collision channels');
                state[key]=e.chaos.overlapping(overlap[1],overlap[2]);
                continue;
            }
            const joint=/^joint\.(.+)\.(broken|twist|swing2|swing1)$/.exec(key);
            const car=/^vehicle\.(.+)\.(x|y|z|speed|contacts)$/.exec(key);
            const vertex=/^cloth\.(.+)\.(\d+)\.([xyz])$/.exec(key);
            if(!match&&!joint&&!car&&!vertex)continue;
            check(e.chaos,'No imported physics profile for '+key);
            if(joint) {
                state[key]=joint[2]==="broken"?e.chaos.broken(joint[1]):e.chaos.angles(joint[1])[joint[2]];
                continue;
            }
            if(vertex){
                state[key]=e.chaos.clothPoint(vertex[1],Number(vertex[2]))['xyz'.indexOf(vertex[3])];
                continue;
            }
            if(car){
                const v=e.chaos.vehicle(car[1]), k=car[2];
                state[key]=k.length===1?v.position['xyz'.indexOf(k)]:v[k];
                continue;
            }
            const [,name,field]=match;
            const b=e.chaos.body(name);
            state[key]=field==='speed'?Math.hypot(...b.velocity):
                field.length===1?b.position['xyz'.indexOf(field)]:b[field];
        }
    }
    function physicsPreview() {
        check(e.chaos,'No imported physics profile');
        e.play(2);
        gameplay?.reset(true);
        const snapshot=()=>scene.chaos.bodies.map(([key])=>e.chaos.body(key).position);
        const initial=snapshot();
        const probes=(scene.chaos.cloth??[]).map(([name,,,count])=>{
            const index=count-1;
            return {name,index,start:e.chaos.clothPoint(name,index)};
        });
        let contacts=0;
        for(let i=0;i<30;i++) {
            e.draw(1/20);
            gameplay?.advance();
            if(gameplay?.overlaps)gameplay.step(e.chaos.drainOverlaps());
            contacts=Math.max(contacts,e.stats[59]);
            check(e.stats.every(Number.isFinite),'Physics preview produced invalid telemetry');
        }
        // Resolve temporal history without advancing the simulation.
        for(let i=0;i<(e.taa?10:1);i++)e.draw(0);
        const moved=[];
        snapshot().forEach((p,i)=>{
            check(p.every(Number.isFinite),'Non-finite simulated position');
            if(Math.hypot(...delta(p,initial[i]))>.001)moved.push(scene.chaos.bodies[i][0]);
        });
        const joints=scene.chaos.joints.concat(scene.chaos.sliders??[]);
        const broken=joints.filter(([name])=>e.chaos.broken(name)).map(([name])=>name);
        for(const probe of probes) {
            probe.end=e.chaos.clothPoint(probe.name,probe.index);
            check(probe.end.every(Number.isFinite),'Non-finite simulated cloth position');
        }
        return {png:png(),elapsed:e.stats[53],peakContacts:contacts,moved,broken,
            ...(gameplay?{gameplay:gameplay.state()}:{}),
            ...(probes.length?{cloth:probes}:{})};
    }
    function expectations(state,spec) {
        check(spec && typeof spec==='object'&&!Array.isArray(spec),'Invalid expect object.');
        const failed=[];
        for(const [name,expected] of Object.entries(spec)) {
            check(Object.hasOwn(state,name),'Unknown expectation '+name);
            const actual=state[name];
            let match;
            if(expected && typeof expected==='object') {
                const keys=Object.keys(expected);
                check(typeof actual==='number' && keys.length && keys.every(k=>
                    ['min','max'].includes(k)&&Number.isFinite(expected[k])) &&
                    (expected.min??-Infinity)<=(expected.max??Infinity),'Use a numeric min/max range for '+name);
                match=actual>=(expected.min??-Infinity)&&actual<=(expected.max??Infinity);
            } else {
                check(typeof expected===typeof actual,'Wrong type for '+name);
                match=expected===actual;
            }
            if(!match) failed.push({name,expected,actual});
        }
        return failed;
    }
    function playtest() {
        check(ocean||typeof e.play==='function','Compile the gameplay module for a playtest.');
        const axes=ocean?['right','forward']:['right','forward','up','yaw','pitch'];
        const buttons=ocean?[]:['sprint','jump','throw','interact','flight','respawn'];
        const steps=r.steps??(ocean?[
            {frames:60,forward:1,expect:{speed:{min:.3},grounded:false}},
            {frames:90,forward:1,right:1,expect:{distance:{min:.4},playing:true}}
        ]:[
            {frames:18,expect:{playing:true}},
            {frames:32,forward:1},
            {frames:18,forward:1,jump:true},
            {frames:48,expect:{playing:true}}
        ]);
        check(Array.isArray(steps)&&steps.length>0&&steps.length<=1024,'Expected 1–1024 playtest steps.');
        let frames=0;
        const results=[];
        const keyboard=window.schwartz.keyboard;
        keyboard?.clear();
        if(ocean)ocean.reset();else e.play(1);
        gameplay?.reset(true);
        e.draw(0);
        const start=gameState();
        check(start.playing,'Could not start gameplay.');
        for(const [index,step] of steps.entries()) {
            check(step&&typeof step==='object'&&!Array.isArray(step),'Invalid playtest step '+index);
            const n=step.frames??1;
            check(Number.isInteger(n)&&n>=1&&frames+n<=18000, 'Use 1–18,000 total simulation frames.');
            if(!ocean)e.input[6]=0;
            for(const [key,value] of Object.entries(step)) {
                if(key==='expect'||key==='frames') continue;
                if(key==="pressKey"||key==="releaseKey"){
                    const bound=gameplay?.codes.has(value);
                    check(bound||keyboard?.has(value),"Expected a bound key code in "+key);
                    if(bound)gameplay.key(value,key==="pressKey");
                    if(keyboard?.has(value)&&!gameplay?.consumed.has(value))
                        keyboard.key(value,key==="pressKey");
                    continue;
                }
                if(key==='clothWind'){
                    check(e.chaos?.clothWind&&Array.isArray(value)&&value.length===4&&typeof value[0]==='string',
                        'Use clothWind [panel, x, y, z] in a cloth scene');
                    e.chaos.clothWind(value[0],value.slice(1));
                    continue;
                }
                if(key==='drive'){
                    check(e.chaos?.drive&&Array.isArray(value)&&value.length===4&&typeof value[0]==='string'&&value.slice(1).every(Number.isFinite),
                        'Use drive [vehicle, throttle, steer, brake] in a vehicle scene');
                    e.chaos.drive(value[0],{throttle:value[1],steer:value[2],brake:value[3]});
                    continue;
                }
                if(key==='fireField'){
                    check(e.chaos?.fireField&&typeof value==='string','Use fireField with a radial field name');
                    e.chaos.fireField(value);
                    continue;
                }
                if(key==='impulse') {
                    check(e.chaos&&Array.isArray(value)&&value.length===4&&typeof value[0]==='string',
                        'Use impulse [body, x, y, z] in a physics scene');
                    e.chaos.impulse(value[0],value.slice(1));
                    continue;
                }
                if(axes.includes(key)) {
                    const limit=key==='yaw'?1e4:key==='pitch'?1.567:1;
                    check(Number.isFinite(value)&&Math.abs(value)<=limit,'Invalid '+key+' in step '+index);
                } else check(buttons.includes(key)&&typeof value==='boolean','Invalid playtest flag '+key);
            }
            const prior=gameState();
            keyboard?.axes();
            if(!ocean) for(const [i,key] of axes.entries())
                e.input[i]=step[key]??(i>=3?prior[key]:keyboard&&i<2?e.input[i]:0);
            for(const [i,key] of buttons.entries())
                e.input[i+5]=Number(step[key]??(keyboard&&key==="jump"?e.input[6]:false));
            const counts=gameplay?.overlaps?{edges:new Map(),dropped:0}:null;
            let peakContacts=0,peakFeet=-Infinity,eventMask=0;
            for(let f=0;f<n;f++) {
                if(ocean){
                    ocean.step(1/60,step.forward??0,step.right??0);
                    ocean.camera('follow');
                }
                e.draw(1/60);
                gameplay?.advance();
                if(counts){
                    const batch=e.chaos.drainOverlaps();
                    gameplay.step(batch);
                    counts.dropped+=batch.dropped;
                    for(const edge of batch.events){
                        const key=edge.type[0].toLowerCase()+edge.type.slice(1)+"."+edge.trigger+"/"+edge.body;
                        if(step.expect&&Object.hasOwn(step.expect,key))
                            counts.edges.set(key,(counts.edges.get(key)??0)+1);
                    }
                }
                check(e.stats.every(Number.isFinite),'Invalid simulation at frame '+(frames+f));
                peakContacts=Math.max(peakContacts,e.stats[59]);
                peakFeet=Math.max(peakFeet,e.stats[62]);
                eventMask|=e.stats[52];
            }
            frames+=n;
            const state=gameState();
            const distance=Math.hypot(state.x-prior.x,state.z-prior.z);
            Object.assign(state,ocean?{distance}:{distance,peakContacts,peakFeet,eventMask});
            if(gameplay)Object.assign(state,gameplay.state());
            physicsChecks(state,step.expect??{},counts);
            const failed=expectations(state,step.expect??{});
            const {expect={},frames:duration=1,...inputs}=step;
            results.push({step:index,frame:frames,duration,inputs,expect,state,failed});
        }
        sync();
        valid();
        return {passed:results.every(x=>!x.failed.length),frames,start,steps:results,
            assertions:steps.reduce((n,x)=>n+Object.keys(x.expect??{}).length,0)};
    }
    window.captureAgent={still,movie,benchmark,playtest,physicsPreview};
};
