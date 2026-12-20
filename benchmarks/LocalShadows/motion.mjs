// Calibrated direct-light readback and stable moving-blocker image pairs.
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
import {readFileSync,writeFileSync,mkdirSync} from "node:fs";
import {parseArgs} from "node:util";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {png} from "../../tests/showcase/rgba.mjs";

const str={type:"string"},flag={type:"boolean"};
const {values:args}=parseArgs({options:{site:str,out:str,hardware:flag,webgl:flag}});
assert(args.site&&args.out,"Use --site paired-build --out fresh-directory [--hardware] [--webgl]");
const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const sha=data=>createHash("sha256").update(data).digest("hex");
const size=[1280,720];
async function compare({size,backend,hardware,after}){
    const check=(v,why)=>{if(!v)throw Error(why)};
    const [width,height]=size;
    const {createEngine}=await import("/engine.mjs");
    const canvas=Object.assign(document.createElement("canvas"),{width,height});
    document.body.append(canvas);
    const e=await createEngine(canvas,0,{backend}),d=e.device,{gpu,gl}=d,errors=[];
    gpu?.addEventListener("uncapturederror",event=>errors.push(event.error.message));
    check(e.backend===backend&&d.hdr&&(!hardware||!(/swiftshader|llvmpipe|lavapipe|software raster/i.test(d.name)
        ||gpu?.adapterInfo?.isFallbackAdapter)),"Unexpected adapter "+d.name);
    check(after===!!e.setLocalShadowBudget,"Unexpected local shadow feature");
    const healthy=()=>check(!d.error&&!errors.length&&(!gl||(!gl.isContextLost()&&!gl.getError())),
        String(d.error?.message||errors[0]||"Invalid GL draw"));
    const drain=async()=>{if(gpu)await gpu.queue.onSubmittedWorkDone();else gl.finish();healthy()};
    let writes=[];
    if(gpu){
        const original=GPUQueue.prototype.writeBuffer;
        GPUQueue.prototype.writeBuffer=function(buffer,offset,data,...rest){
            if(buffer===d.panelBuffer)writes.push({slot:offset/d.panelStride,code:data[0]});
            return original.call(this,buffer,offset,data,...rest);
        };
    }else{
        const original=gl.viewport;
        gl.viewport=function(x,y,w,h){
            if(w===512&&h===512)writes.push({slot:(x+4*y)/512});
            return original.call(this,x,y,w,h);
        };
    }
    const draw=()=>{
        writes=[];e.draw(0);
        const s=e.localShadowStats?.()??e.lightingStats().panels;
        check(s.refreshed<=s.resident&&s.resident<=(s.budget??16),"Page budget exceeded "+JSON.stringify(s));
        if(after){
            check(s.resident===s.points*6+s.spots+s.panels,"Incomplete point cube");
            check(writes.length===s.refreshed&&new Set(writes.map(r=>r.slot)).size===writes.length&&
                writes.every(r=>Number.isInteger(r.slot)&&r.slot>=0&&r.slot<s.budget),
                "GPU page writes disagree with the planner "+JSON.stringify({s,writes}));
            if(s.resident){
                const storage=s.tileSize*s.tileSize*s.storage;
                const actual=gpu?d.textures[43].tex:d.targets[43];
                check(actual.width*actual.height===storage,"Local depth backing size");
            }
        }
        healthy();return s;
    };
    async function read(display=false){
        const bpp=display?4:8;
        let pixels;
        if(gl){
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,display?null:d.targets[11].fbo);
            pixels=display?new Uint8Array(width*height*4):new Float32Array(width*height*4);
            gl.readPixels(0,0,width,height,gl.RGBA,display?gl.UNSIGNED_BYTE:gl.FLOAT,pixels);
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
        }else{
            const buffer=gpu.createBuffer({size:width*height*bpp,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try{
                const encoder=gpu.createCommandEncoder();
                encoder.copyTextureToBuffer({texture:display?d.context.getCurrentTexture():d.textures[11].tex},
                    {buffer,bytesPerRow:width*bpp},[width,height]);
                gpu.queue.submit([encoder.finish()]);
                await buffer.mapAsync(GPUMapMode.READ);
                const Type=display?Uint8Array:Float16Array;
                pixels=new Type(buffer.getMappedRange()).slice();
            }finally{buffer.destroy()}
        }
        healthy();
        if(display&&gpu&&d.format.startsWith("bgra")){
            for(let i=0;i<pixels.length;i+=4){const x=pixels[i];pixels[i]=pixels[i+2];pixels[i+2]=x;}
        }
        return pixels;
    }
    const captures=[];
    async function capture(name){
        const stats=draw(),image=await read(true);
        const rgba=new Uint8Array(image.length),stride=4*width;
        let lo=255,hi=0;
        for(let y=0;y<height;y++){
            const row=gl?height-1-y:y;
            rgba.set(image.subarray(row*stride,(row+1)*stride),y*stride);
        }
        for(let i=0;i<rgba.length;i+=4){lo=Math.min(lo,rgba[i]);hi=Math.max(hi,rgba[i]);}
        check(hi-lo>42,"Blank display image");
        const chunks=[];
        for(let i=0;i<rgba.length;i+=32768)chunks.push(String.fromCharCode(...rgba.subarray(i,i+32768)));
        const hash=await window.save(name,btoa(chunks.join("")));
        captures.push({name,hash,camera:e.camera.slice(),stats});
        await drain();
    }
    const pose=(eye,aim,fov)=>{
        const [x,y,z]=aim.map((v,i)=>v-eye[i]);
        e.camera=[...eye,Math.atan2(x,-z),Math.atan2(y,Math.hypot(x,z)),fov];
    };
    const actor=(kind,pos,size,color,rough=.58,metal=0,glow=0,flags=0)=>{
        const a=e.createActor(kind,pos);
        a[2]=flags;
        a.splice(9,10,...size,...color,rough,metal,glow,-1);
        a[19]=0;e.addActor(a);return a;
    };
    const lamp=(flags,pos,glow=34,size=[1.06,.7,.04],color=[1,.94,.85])=>{
        const a=actor(15,pos,flags===256?[64,1,1]:size,color,.52,0,glow,flags);
        a[27]=14;return a;
    };
    const hdr=async enabled=>{
        e.setRectLights(true,enabled);
        draw();
        return read();
    };
    const value=(image,x,y)=>image[((gl?height-1-y:y)*width+x)*4];
    try{
        e.quality=3;e.taa=false;e.setRenderScale?.(100);
        if(gpu)check(e.setTiledLights(true),"Tiled lighting missing");
        Object.assign(e.settings,{4:0,6:0,7:0,11:0,12:0,13:1,14:1,15:.18,38:0});
        e.updateSettings();e.actors=[];
        pose([0,10,7],[0,10,0],43);
        actor(0,[0,10,-.1],[12,7,.2],[.76,.75,.73],.85);
        const block=actor(0,[-.5,10,.4],[.88,1.56,.08],[.92,.4,.06]);
        const light=lamp(512,[-2.65,10,3.25]);
        // Receiver lies at z=0. Project the blocker's rightmost front
        // edge along rays from the emitter's two horizontal edges.
        const scale=height/(14*Math.tan(43*Math.PI/360));
        const curve=[];
        for(const [i,distance] of [.29,.48,.67,.86,1.05,1.24,1.43].entries()){
            block[3]=-.60+i*.06;block[5]=distance-.04;
            e.updateActors();
            const lit=await hdr(false),shadow=await hdr(true);
            const H=light[5],b=block[3]+block[9]/2;
            const edge=(b*H-light[3]*distance)/(H-distance);
            const projected=light[9]*distance/(H-distance);
            const expected=.8*projected;
            const x0=Math.max(0,Math.ceil(width*.5+(b*7/(7-distance)+.025)*scale));
            const x1=Math.min(width-1,Math.floor(width*.5+(edge+projected+.21)*scale));
            const samples=[];
            for(let x=x0;x<=x1;x++){
                let sum=0;
                for(let y=height/2-3;y<=height/2+3;y++){
                    const open=value(lit,x,y),shaded=value(shadow,x,y);
                    check(open>.0001&&Number.isFinite(shaded),"Bad HDR reference");
                    sum+=shaded/open;
                }
                samples.push(sum/7);
            }
            // The profile can also include the left edge of a detached
            // silhouette. Follow only the rising edge right of the umbra,
            // even if the noisier build crosses 10% more than once.
            const dark=samples.indexOf(Math.min(...samples));
            const crossing=target=>{
                for(let x=dark+1;x<samples.length;x++){
                    if(samples[x]>=target&&samples[x-1]<target){
                        const t=(target-samples[x-1])/(samples[x]-samples[x-1]);
                        return (x+x0-.5+t-width*.5)/scale;
                    }
                }
                return null;
            };
            const a=crossing(.1),mid=crossing(.5),z=crossing(.9);
            const components=samples.filter((v,j)=>v<.5&&(j===0||samples[j-1]>=.5)).length;
            const resets=samples.slice(1).map((v,j)=>Math.max(0,samples[j]-v));
            const row={distance,x:block[3],expected,edge,observed:a===null||z===null?null:z-a,mid,
                components,maxReversal:Math.max(...resets),minimum:Math.min(...samples),maximum:Math.max(...samples)};
            curve.push({...row,profile:samples.map(n=>Math.round(n*1000)/1000),x0});
            if(after)check(components===1&&row.observed>0&&Math.abs(mid-edge)<.15,
                "Disconnected or misplaced shadow "+JSON.stringify(row));
        }
        if(after)check(curve.every((r,i)=>i===0||r.observed>curve[i-1].observed)&&
            curve.every(r=>Math.abs(r.observed-r.expected)<Math.max(.09,.30*r.expected)),
            "Penumbra width "+JSON.stringify(curve.map(r=>[r.distance,r.expected,r.observed])));
        const faces=[];
        if(after){
            // Place a floor, ceiling or wall around the point source and
            // observe the shadow centre obliquely to avoid the blocker.
            for(let face=0;face<6;face++){
                e.actors=[];
                const axis=face>>1,side=(axis+1)%3,sign=face%2?-1:1;
                const pos=(z,x=0)=>[0,10,0].map((v,i)=>v+(i===axis?z*sign:i===side?x:0));
                const dims=[6,6,6];dims[axis]=.2;
                actor(0,pos(3.1),dims,[.74,.72,.72]);
                actor(0,pos(1.5),[.47,.47,.47],[.5,.5,.5]);
                lamp(0,pos(0));pose(pos(0,1.6),pos(3),42);e.updateActors();
                const open=value(await hdr(false),width/2,height/2);
                const closed=value(await hdr(true),width/2,height/2);
                check(open>.001&&closed<open*.18,"Cube face "+face+" "+JSON.stringify({open,closed}));
                faces.push({face,open,closed});
            }
        }
        // The three samples around a cube-face boundary should agree.
        // Rotate a spotlight toward the same blocker, then away from it.
        const checks={};
        if(after){
            e.actors=[];
            pose([3,10,6],[3,10,0],42);
            actor(0,[3,10,-.1],[12,7,.2],[.76,.75,.73],.85);
            actor(0,[1.5,10,1.5],[.55,.55,.55],[.5,.5,.5]);
            const test=lamp(0,[0,10,3]);
            e.updateActors();
            for(const type of ["seam","spot"]){
                if(type==="spot"){
                    test[2]=256;test[9]=32;test[7]=-45;e.updateActors();
                }
                const open=await hdr(false),shadow=await hdr(true);
                checks[type]=[-14,0,14].map(dx=>{
                    const x=width/2+dx,y=height/2;
                    const lit=value(open,x,y),shaded=value(shadow,x,y);
                    check(lit>.001&&shaded<lit*.14,"Leak at "+type+" "+JSON.stringify({dx,lit,shaded}));
                    return {dx,lit,shaded};
                });
            }
            test[2]|=4;e.updateActors();
            const disabled=value(await hdr(true),width/2,height/2);
            check(Math.abs(disabled-checks.spot[1].lit)<.002,"NO_SHADOW ignored");
            test[2]=256;test[7]=45;e.updateActors();
            const outside=value(await hdr(true),width/2,height/2);
            check(outside<.001,"Spot leaked outside authored cone");
            checks.spotControl={disabled,outside};
        }
        // Identical industrial fixture and lighting for the display pairs.
        // The small registration marks are physical geometry in both scenes.
        const neutral=[.22,.28,.35], warm=[.89,.43,.075], ink=[.10,.145,.20];
        const fixture=()=>{
            e.actors=[];pose([1.24,10.86,5.75],[-.05,10,.45],45.7);
            Object.assign(e.settings,{4:.38,6:.35,12:-.15,13:1.10,14:1.06});e.updateSettings();
            const box=(x,y,z,a,b,c,rgb,metal=.38,rough=.41,glow=0)=>{
                const part=actor(0,[x,10+y,z],[a,b,c],rgb,rough,metal,glow,glow?4:0);
                return part;
            };
            box(0,0,-.16,14,9,.32,[.53,.59,.65],.11,.68);
            for(const sign of [-1,1]){
                const x=3.63*sign;
                box(x,0,.07,1.25,8,.13,ink);
                box(x-.46*sign,0,.17,.08,8,.10,neutral);
                box(x-.39*sign,0,.15,.035,8,.03,[.31,.86,1],.1,.41,2.1);
                for(let j=0;j<28;j++)box(x+.13*sign,j*.21-2.95,.18,.7,.065,.09,neutral,.71);
                for(const y of [-1.94,1.94]){
                    box(0,y,-.002,6.1,.018,.014,ink);
                    for(let k=0;k<18;k++){
                        box(k*.30-2.52,y+.13*sign,.005,.014,k%3===0?.135:.07,.012,ink);
                    }
                }
            }
            box(-.82,.33,.15,.24,4.14,.28,neutral,.81);
            box(-.82,.4,.66,.20,.2,1.23,ink,.68);
            box(-.82,.26,1.17,1.53,1.98,.20,ink,.51);
            box(-.82,.26,1.30,1.47,1.89,.11,warm,.16);
            box(-.82,.34,1.39,1.22,1.14,.11,neutral,.82);
            box(-.82,.34,1.46,1.13,1.04,.07,ink,.72);
            const disc=(kind,x,y,z,r,h,c)=>{
                const a=actor(kind,[x,10+y,z],[r,h,r],c,.32,.71);
                a[6]=90;return a;
            };
            disc(2,-.82,.34,1.55,.91,.20,[.55,.59,.64]);
            disc(2,-.82,.34,1.69,.75,.16,ink);
            disc(2,-.82,.34,1.79,.52,.10,warm);
            disc(2,-.82,.34,1.85,.37,.11,[.65,.71,.74]);
            disc(2,-.82,.34,1.911,.32,.022,ink);
            disc(2,-.82,.34,1.928,.23,.023,[.19,.47,.71]);
            for(let i=0;i<24;i++){
                const a=i*Math.PI/12;
                const c=i%6===0?[.54,.87,1]:[.86,.89,.92];
                box(-.82+.206*Math.cos(a),.34+.206*Math.sin(a),1.85,
                    i%6===0?.066:.035,.013,.008,c,.18,.24,i%6===0?2.5:0)[8]=15*i;
            }
            for(let i=0;i<9;i++){
                box(-1.27+.11*i,1.064,1.379,.019,.063,.029,ink);
            }
            for(let i=0;i<12;i++){
                const a=i*Math.PI/6;
                disc(2,-.82+.323*Math.cos(a),.34+.323*Math.sin(a),1.781,.052,.04,[.73,.79,.84]);
            }
            for(const x of [-1.43,-.21])for(const y of [-.56,1.07]){
                disc(2,x,y,1.36,.097,.06,ink);
                box(x,y,1.395,.05,.009,.012,[.71,.75,.78]);
            }
            for(let i=0;i<10;i++){
                box(-1.273+.10*i,-.435,1.364,.061,.16,.026,ink)[8]=-21;
            }
            box(-.82,1.061,1.369,.94,.04,.019,[.23,.81,1],.1,.4,3);
            // Machined side fins, lower cable clamp and depth registration bars.
            for(const side of [-1,1]){
                const x=-.82+side*.79;
                for(let i=0;i<11;i++)box(x,-.34+i*.113,1.2,.086,.061,.14,neutral,.84);
                for(const y of [-.54,1.04]){
                    box(x,y,1.23,.10,.13,.19,ink,.74);
                }
            }
            for(let j=0;j<3;j++){
                actor(2,[-1.03+.16*j,8.78,1.12],[.098,1.28,.098],ink,.32,.66);
                for(const y of [-.83,-1.69]){
                    actor(2,[-1.03+.16*j,10+y,1.12],[.128,.128,.128],neutral,.27,.87);
                }
            }
            box(-.87,-1.91,.54,.73,.19,1.3,neutral,.74);
            box(-.87,-1.91,1.216,.59,.12,.04,warm,.36);
            for(let j=0;j<7;j++){
                const x=1.77+j*.17;
                box(x,-1.59,.015,.083,.162,.024,ink,.15)[8]=-24;
                box(x,1.59,.015,.083,.162,.024,ink,.15)[8]=-24;
            }
        };
        for(const [name,flag] of [["panel",512],["point",0],["spot",256]]){
            fixture();
            lamp(flag,[-3.13,10.98,3.68],flag===512?82:43,[1.32,.68,.04],[1,.83,.62]);
            lamp(4,[2.7,11.44,2.42],9,undefined,[.25,.68,1]);
            lamp(4,[.01,9.82,2.39],1.2,undefined,[.51,.76,1]);
            e.updateActors();e.setRectLights(true,true);
            await capture(name);
        }
        const budget=[];
        if(after){
            e.actors=[];
            pose([0,10,7],[0,10,0],43);
            actor(0,[0,10,-.1],[12,7,.2],[.76,.75,.73]);
            actor(0,[-.49,10,.67],[1,1,.1],warm);
            for(let i=0;i<9;i++){
                lamp(i<2?0:i<6?256:512,[-1.6+i*.4,10,3.25],i<2?45-i:13-i);
            }
            // Exceed the legacy 32-light heap without adding shadow
            // requests. The nine stronger emitters retain their handles.
            for(let i=0;i<32;i++)lamp(4,[-1.4+i*.1,9.2,2.6],.19);
            e.updateActors();
            for(const pages of [16,8,7,6,5,4,1,0,9,16]){
                e.setLocalShadowBudget(pages);
                const first=draw(),warm=draw();
                await drain();
                check(first.budget===pages&&first.requested===19&&first.resident===pages&&
                    warm.refreshed===0&&first.storage===Math.ceil(pages/4)*4,
                    "Bad cold or warm budget "+JSON.stringify({pages,first,warm}));
                budget.push(first);
            }
            if(gpu){
                const grid=e.tiledLightStats();
                check(grid.active&&grid.sources===41,"Missing expanded source set");
                checks.grid=grid;
            }
            for(const invalid of [-1,1.5,17,NaN]){
                let failed=false;
                try{e.setLocalShadowBudget(invalid);}catch(err){failed=err instanceof RangeError}
                check(failed,"Invalid page budget accepted");
            }
        }
        return {backend,adapter:d.name,size,scale,curve,captures,faces,budget,checks};
    }finally{e.dispose()}
}

mkdirSync(args.out,{recursive:true});
async function run(backend,phase){
    const engine=readFileSync(resolve(args.site,phase+".mjs"));
    const browser=await chromium.launch({executablePath:CHROME_BIN,headless:true,
        args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist",
            "--enable-features=Vulkan","--disable-dev-shm-usage","--disable-gpu-shader-disk-cache",
            ...(args.hardware?["--use-angle=vulkan","--use-vulkan=native"]:
                ["--use-angle=swiftshader","--use-vulkan=swiftshader","--enable-unsafe-swiftshader"])]});
    try{
        const errors=[],page=await browser.newPage({viewport:{width:size[0],height:size[1]}});
        page.on("pageerror",error=>errors.push(error.message));
        page.on("console",msg=>{if(msg.type()==="error")console.error(msg.text().slice(0,1500))});
        await page.exposeFunction("save",(name,b64)=>{
            const bytes=png(Buffer.from(b64,"base64"),...size);
            writeFileSync(resolve(args.out,[backend,phase,name].join("-")+".png"),bytes,{flag:"wx"});
            return sha(bytes);
        });
        await page.route("**/*",route=>{
            const url=route.request().url();
            if(url==="http://127.0.0.1/engine.mjs")return route.fulfill({contentType:"text/javascript",body:engine});
            if(url==="http://127.0.0.1/")return route.fulfill({contentType:"text/html",
                body:'<!doctype html><link rel="icon" href="data:,"><body>'});
            return route.abort();
        });
        await page.goto("http://127.0.0.1/");
        const result=await page.evaluate(compare,{size,backend,hardware:!!args.hardware,after:phase==="after"});
        assert.deepEqual(errors,[]);
        console.log(backend,phase,result.adapter,result.curve.map(v=>[v.distance,v.observed,v.maxReversal]));
        writeFileSync(resolve(args.out,backend+"-"+phase+".json"),JSON.stringify(result,null,2)+"\n",{flag:"wx"});
        return {...result,sha256:sha(engine)};
    }finally{await browser.close()}
}
const report={schema:1,size,hardware:!!args.hardware,variants:{}};
for(const backend of ["webgpu",...(args.webgl?["webgl2"]:[])]){
    const before=await run(backend,"before"),after=await run(backend,"after");
    assert.equal(before.adapter,after.adapter);
    for(const [i,a] of after.captures.entries()){
        const b=before.captures[i];
        assert.deepEqual(a.camera,b.camera);
        assert.notEqual(a.hash,b.hash,"Unchanged "+a.name);
    }
    report.variants[backend]={before,after};
}
writeFileSync(resolve(args.out,"motion.json"),JSON.stringify(report,null,2)+"\n",{flag:"wx"});
