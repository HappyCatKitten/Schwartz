#!/usr/bin/env node
// Exercise the real gallery, its in-frame controls, and round trips back to the selected slider.
import assert from "node:assert/strict";
import {spawn} from "node:child_process";
import {resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";
import {parseArgs} from "node:util";

const {values:arg}=parseArgs({options:{
    site:{type:"string",default:"dist/site"},offline:{type:"boolean"},software:{type:"boolean"},
    renderers:{type:"boolean"}
}});
const playwright=process.env.SCHWARTZ_PLAYWRIGHT;
const {chromium}=await import(playwright?pathToFileURL(resolve(playwright)).href:"playwright");
let server,browser;
async function site(){
    if(arg.offline)return pathToFileURL(resolve(arg.site,"index.html")).href;
    if(/^https?:\/\//.test(arg.site))return arg.site.replace(/\/?$/,"/");
    const script=fileURLToPath(new URL("../../tools/serve.py",import.meta.url));
    server=spawn(process.env.PYTHON||"python3",[script,resolve(arg.site),"--port","0"],{stdio:["ignore","pipe","ignore"]});
    return new Promise((ok,no)=>{
        server.stdout.once("data",b=>ok(String(b).match(/http:\/\/[^\s]+/)[0]));
        server.once("exit",()=>no(Error("Scene server stopped.")));
        server.once("error",no);
    });
}
try{
    const url=await site();
    const args=["--ignore-gpu-blocklist","--enable-gpu","--disable-dev-shm-usage",
        ...(arg.renderers?["--enable-unsafe-webgpu"]:[]),
        ...(arg.software?(arg.renderers?["--use-angle=vulkan","--enable-features=Vulkan","--use-vulkan=swiftshader",
            "--use-webgpu-adapter=swiftshader","--enable-unsafe-swiftshader"]:["--use-angle=swiftshader","--enable-unsafe-swiftshader"]):
            ["--use-angle=vulkan","--enable-features=Vulkan","--use-vulkan=native"])];
    browser=await chromium.launch({executablePath:process.env.CHROME_BIN||undefined,args});
    const p=await browser.newPage({viewport:{width:1080,height:762},reducedMotion:"reduce"});
    p.setDefaultTimeout(95000);
    const errors=[];
    p.on("pageerror",error=>errors.push(error.message));
    p.on("response",response=>{if(response.status()>=400)errors.push([response.status(),response.url()])});
    if(arg.offline)p.on("request",r=>{if(/^https?:/.test(r.url()))errors.push(r.url())});
    const root=url+"?test="+Date.now();
    const open=async hash=>{
        await p.goto(root+"#"+hash,{waitUntil:"domcontentloaded"});
        await p.waitForFunction(h=>location.hash==="#"+h,hash);
    };
    const screen=async part=>{
        await p.locator("#screen iframe").waitFor();
        const iframe=await p.waitForFunction(q=>{
            const f=document.querySelector("#screen iframe");
            return f?.src.includes(q)&&f;
        },part);
        const frame=await iframe.asElement().contentFrame();
        await frame.waitForURL(u=>u.href.includes(part),{waitUntil:"domcontentloaded"});
        return frame;
    };
    const compare=async path=>{
        await p.waitForFunction(h=>location.hash==="#"+h&&document.querySelector("#upgrades").open&&
            !document.querySelector("#upgrade-stage").hidden&&document.querySelectorAll("#upgrade-images img").length===2,path);
        assert.equal(await p.locator("#step-list").inputValue(),path.split("/")[1]);
        assert.equal(await p.locator("#upgrade-reveal").inputValue(),"50");
        assert.equal(await p.locator("#screen iframe").count(),0);
    };
    const play=async (hash,part)=>{
        await open(hash);
        await compare(hash);
        await p.locator("#upgrade-open").click();
        assert.equal(await p.locator("#return").getAttribute("aria-label"),"Back to Upgrades");
        return screen(part);
    };
    const back=async path=>{
        await p.locator("#return").click();
        await compare(path);
        assert.deepEqual(errors,[]);
        console.log("OK",path);
    };
    if(arg.renderers){
        await open("run/dyson-sphere");
        const select=p.locator("#renderer");
        await select.waitFor();
        const url=await p.url();
        for(const backend of ["webgl2","webgpu","auto"]){
            await select.selectOption(backend);
            await p.waitForFunction(()=>!document.querySelector("#renderer").hidden);
            assert.equal(await select.inputValue(),backend);
            assert.equal(p.url(),url);
            assert.equal(await p.locator("#problem").isVisible(),false);
            if(backend!=="auto"){
                const frame=await screen("backend="+backend);
                await frame.locator("#wait").waitFor({state:"detached"});
                assert.equal(await frame.evaluate(()=>!!document.querySelector("canvas").getContext(
                    new URLSearchParams(location.search).get("backend"))),true);
            }
            console.log("OK",backend,await select.locator("option").first().textContent());
        }
        for(const width of [320,390,601,760,1060]){
            await p.setViewportSize({width,height:724});
            assert(await p.evaluate(()=>{
                const bar=document.querySelector("#playerBar");
                return bar.scrollWidth<=bar.clientWidth&&bar.scrollHeight<=bar.clientHeight;
            }),"Renderer selector did not fit at "+width+"px");
        }
        await p.locator("#return").click();
        assert.deepEqual(errors,[]);
    }
    const room=await play("upgrades/9",arg.offline?"Lightwell.html":"lightwell.html");
    const opening=room.locator("#slide");
    await opening.fill("50");
    await room.waitForFunction(()=>document.querySelector("#aperture")?.value==="50%");
    assert.equal(await room.locator("#closed").isVisible(),false);
    await room.locator("#reverse").click();
    assert.equal(await room.locator("#reverse").getAttribute("aria-pressed"),"true");
    await room.locator("#reset").click();
    assert.equal(await opening.inputValue(),"100");
    await room.locator("#compare").click();
    assert.equal(await room.locator("#compare").getAttribute("aria-pressed"),"true");
    await room.locator("#shutter").click();
    await room.locator("#closed").waitFor();
    await room.locator("#reopen").click();
    await room.waitForFunction(()=>document.querySelector("#aperture")?.value==="100%");
    await room.locator("#tests").click();
    await room.waitForFunction(()=>document.querySelector("#outcome")?.textContent.startsWith("Passed all"));
    console.log("Lightwell",await room.locator("#outcome").textContent());
    await back("upgrades/9");
    const half=await play("upgrades/11","opening=50");
    await half.waitForFunction(()=>document.querySelector("#aperture")?.value==="50%");
    if(arg.renderers&&!arg.software){
        const select=p.locator("#renderer");
        await select.selectOption("webgl2");
        const fallback=await screen("backend=webgl2");
        await fallback.waitForFunction(()=>document.querySelector("#stats")?.textContent.startsWith("WebGL 2"));
        assert.equal(await fallback.locator("#slide").inputValue(),"50");
        await select.selectOption("auto");
        await (await screen("opening=50")).waitForFunction(()=>document.querySelector("#stats")?.textContent.startsWith("WebGPU"));
    }
    await back("upgrades/11");

    const sun=await play("upgrades/12","view=aerial");
    const aerial=async(f,mode)=>{
        await f.waitForFunction(()=>window.lab&&document.querySelector("#boot").hidden);
        assert.deepEqual(await f.evaluate(()=>[lab.index,lab.mode,lab.engine.quality]),[5,mode,1]);
    };
    await aerial(sun,0);
    if(arg.renderers&&!arg.software){
        const select=p.locator("#renderer");
        await sun.waitForFunction(()=>lab.engine.lightingStats().shadowFeedback?.active);
        await select.selectOption("webgl2");
        const fallback=await screen("backend=webgl2");
        await aerial(fallback,0);
        assert.equal(await fallback.locator("#feedback").isDisabled(),true);
        await select.selectOption("auto");
        const auto=await screen((arg.offline?"Sundial":"sundial")+".html?view=aerial");
        await auto.waitForFunction(()=>window.lab?.engine.backend==="webgpu");
    }
    await back("upgrades/12");
    await aerial(await play("upgrades/12/2","mode=coverage"),2);
    await back("upgrades/12/2");

    const globe=await play("upgrades/13","view=globe");
    const exhibitReady=async(frame,count,detail=false)=>{
        await frame.waitForFunction(count=>{
            const s=document.querySelector("#stats")?.textContent;
            return s?.includes(count+" / "+count+" bounces");
        },count);
        assert.equal(await frame.locator("#room [aria-pressed=true]").getAttribute("data-value"),"globe");
        assert.equal(await frame.locator("#bounces [aria-pressed=true]").getAttribute("data-value"),String(count));
        assert.equal(await frame.locator("#reverse").getAttribute("aria-pressed"),String(detail));
    };
    await exhibitReady(globe,4);
    await globe.locator('#bounces [data-value="0"]').click();
    await exhibitReady(globe,0);
    assert.equal(await globe.locator("#compare").isDisabled(),true);
    await globe.locator('#bounces [data-value="2"]').click();
    await exhibitReady(globe,2);
    await globe.locator("#reverse").click();
    await globe.locator("#compare").click();
    await globe.locator("#pair").waitFor();
    await exhibitReady(globe,2,true);
    if(arg.renderers&&!arg.software){
        const select=p.locator("#renderer");
        await select.selectOption("webgl2");
        await exhibitReady(await screen("backend=webgl2"),2,true);
        await select.selectOption("auto");
        await exhibitReady(await screen("bounces=2"),2,true);
    }
    await back("upgrades/13");
    const detail=await play("upgrades/13/2","mode=detail");
    await exhibitReady(detail,4,true);
    await detail.locator('#room [data-value="mirror"]').click();
    await detail.locator("#mix").waitFor();
    await detail.locator('#room [data-value="globe"]').click();
    await exhibitReady(detail,4);
    await back("upgrades/13/2");

    await open("upgrades/14");
    await compare("upgrades/14");
    // Both halves travel in one stream. The player displays just one
    // half-height crop and combines the images at the current slider.
    await p.locator("#upgrade-play").click();
    await p.waitForFunction(()=>{
        const c=document.querySelector("#upgrade-motion");
        return !c.hidden&&c.width===1280&&c.height===720;
    });
    await p.locator("#upgrade-play").click();
    const station=await play("upgrades/14","view=1");
    const platform=async(frame,n)=>{
        await frame.waitForFunction(n=>document.querySelector("#wait")?.hidden&&
            document.querySelector("#view").textContent==="0"+n,n);
    };
    await platform(station,1);
    if(arg.renderers&&!arg.software){
        const select=p.locator("#renderer");
        const pressed=(frame,button)=>frame.locator("#"+button).getAttribute("aria-pressed");
        assert.equal(await pressed(station,"hierarchical"),"true");
        await station.locator("#standard").click();
        assert.equal(await pressed(station,"standard"),"true");
        await station.locator("#next").click();
        await platform(station,2);
        await select.selectOption("webgl2");
        const gl=await screen("backend=webgl2");
        await platform(gl,2);
        assert.equal(await gl.locator("#hierarchical").isHidden(),true);
        await select.selectOption("auto");
        const auto=await screen("trace=standard");
        await platform(auto,2);
        assert.equal(await pressed(auto,"standard"),"true");
        await auto.locator("#hierarchical").click();
        assert.equal(await pressed(auto,"hierarchical"),"true");
    }
    await back("upgrades/14");
    await platform(await play("upgrades/14/2","view=3"),3);
    await back("upgrades/14/2");

    const validateRails=async(frame,mode,tilt=false)=>{
        const [w,h]=mode==="reference"?[1920,1080]:[640,360];
        await frame.waitForFunction(([w,h,mode])=>{
            const c=document.querySelector("#live");
            return document.querySelector("#boot")?.hidden&&c.width===w&&c.height===h&&
                document.querySelector("#probes [aria-pressed=true]")?.dataset.value===mode;
        },[w,h,mode]);
        assert.equal(await frame.locator("#room [aria-pressed=true]").getAttribute("data-value"),"rails");
        assert.equal(await frame.locator("#reverse").getAttribute("aria-pressed"),String(tilt));
        assert.equal(await frame.locator("#compare").isDisabled(),mode!=="adaptive");
    };
    const rails=await play("upgrades/15","view=rails");
    await validateRails(rails,"adaptive");
    await rails.locator("#compare").click();
    await rails.locator("#pair").waitFor();
    for(const mode of ["regular","reference","adaptive"]){
        await rails.locator('#probes [data-value="'+mode+'"]').click();
        await validateRails(rails,mode);
        assert.equal(await rails.locator("#pair").isHidden(),true);
    }
    await rails.locator("#reverse").click();
    await validateRails(rails,"adaptive",true);
    if(arg.renderers&&!arg.software){
        const select=p.locator("#renderer");
        await select.selectOption("webgl2");
        const fallback=await screen("backend=webgl2");
        await validateRails(fallback,"adaptive",true);
        await fallback.locator('#probes [data-value="regular"]').click();
        await validateRails(fallback,"regular",true);
        await select.selectOption("auto");
        await validateRails(await screen("probes=regular"),"regular",true);
    }
    await back("upgrades/15");
    const slats=await play("upgrades/15/2","mode=tilt");
    await validateRails(slats,"adaptive",true);
    await slats.locator('#room [data-value="mirror"]').click();
    await slats.locator("#mix").waitFor();
    assert.equal(await slats.locator("#probe-group").isHidden(),true);
    await back("upgrades/15/2");

    await open("upgrades/16");
    await compare("upgrades/16");
    await p.locator("#upgrade-play").click();
    await p.waitForFunction(()=>{
        const c=document.querySelector("#upgrade-motion");
        return !c.hidden&&c.width===1280&&c.height===720;
    });
    await p.locator("#upgrade-play").click();
    const orbit=await play("upgrades/16","mode=motion");
    const moving=async(frame,count)=>{
        await frame.waitForFunction(count=>document.querySelector("#boot")?.hidden&&
            document.querySelector("#stats").textContent.includes(count+" / 2 bounces"), count);
        assert.equal(await frame.locator("#swing").getAttribute("aria-pressed"),"true");
        assert.equal(await frame.locator("#compare").isHidden(),true);
    };
    if(arg.renderers&&!arg.software){
        const select=p.locator("#renderer");
        await moving(orbit,2);
        await orbit.locator("#reuse").click();
        await moving(orbit,0);
        await select.selectOption("webgl2");
        const fallback=await screen("backend=webgl2");
        await moving(fallback,0);
        assert.equal(await fallback.locator("#reuse").isHidden(),true);
        await select.selectOption("auto");
        const again=await screen("links=0");
        await moving(again,0);
        await again.locator("#reuse").click();
        await moving(again,2);
        await again.locator("#swing").click();
        await again.waitForFunction(()=>document.querySelector("#stats").textContent.includes("2 / 2 bounces"));
        assert.equal(await again.locator("#swing").getAttribute("aria-pressed"),"false");
        assert.equal(await again.locator("#reuse").isHidden(),true);
    }else{
        await orbit.waitForFunction(()=>document.querySelector("#boot")?.hidden);
        assert.equal(await orbit.locator("#swing").getAttribute("aria-pressed"),"true");
    }
    await back("upgrades/16");

    const street=await play("upgrades/9/2","camera=1");
    await street.waitForFunction(()=>window.film?.e.lightingStats().surfaceCache?.history);
    assert.deepEqual(await street.evaluate(()=>[film.mode,film.inputs.get("cache-view").value,
        film.e.lightingStats().surfaceCache.reflections]),[1,"lit",true]);
    await back("upgrades/9/2");
    const contact=await play("upgrades/18/2","aoView=1");
    await contact.waitForFunction(()=>window.film?.e.debug===3);
    assert.deepEqual(await contact.evaluate(()=>[film.mode,film.inputs.get("ao").value,
        film.inputs.get("ao-view").checked]),[1,"half",true]);
    await contact.locator("#effects").click();
    await contact.locator("#fx-ao").selectOption("full");
    await contact.locator("#fx-cache-view").selectOption("coverage");
    assert.equal(await contact.locator("#fx-ao-view").isChecked(),false);
    assert.equal(await contact.evaluate(()=>film.e.debug),0);
    await contact.locator("#fx-indirect").click();
    assert.equal(await contact.locator("#fx-cache-view").inputValue(),"lit");
    assert.equal(await contact.evaluate(()=>film.e.debug),4);
    await contact.locator("#fx-ao-view").click();
    assert.equal(await contact.locator("#fx-indirect").isChecked(),false);
    assert.equal(await contact.evaluate(()=>film.e.debug),3);
    await back("upgrades/18/2");
    const faces=await play("upgrades/19","lighting=coverage");
    await faces.waitForFunction(()=>window.film?.inputs.get("cache-view").value==="coverage");
    assert.deepEqual(await faces.evaluate(()=>[film.mode,film.e.lightingStats().surfaceCache.cards,
        film.e.lightingStats().surfaceCache.staticBytes]),[1,212171,19240960]);
    await back("upgrades/19");
    for(const [suffix,weather,preset] of [["","storm",3],["/2","clear",0],["/3","heavy-storm",4]]){
        const path="upgrades/20"+suffix;
        const ocean=await play(path,"weather="+weather);
        await ocean.waitForFunction(()=>window.film?.ready||window.schwartzError);
        // This suite requests reduced motion. The first view is the still
        // orbit camera and automatic lightning starts disabled.
        assert.deepEqual(await ocean.evaluate(()=>[film.simulation.ship.asset,film.simulation.preset,
            film.tour,film.mode,document.getElementById("bolts").checked]),["Sable",preset,false,"orbit",false]);
        for(const mode of ["director","follow"]){
            await ocean.locator("#lens").click();
            assert.equal(await ocean.evaluate(()=>film.mode),mode);
        }
        await back(path);
    }
    const fort=await play("upgrades/10","geometry=stream");
    const ready=async (f,mode,time)=>{
        await f.waitForFunction(()=>{
            const s=window.film?.geometry?.stats();
            if(!(s?.mounted>=4&&s.mounted===s.available))return false;
            const mesh=film.e.geometryStats();
            // Coarse flushes refinements and submits roots as regular meshes.
            return s.mode==="roots"?mesh.resident===s.available&&mesh.calls===0:mesh.calls>0;
        });
        const state=await f.evaluate(()=>[film.geometry.stats().mode,film.time,film.paused,film.geometry.stats().failures]);
        assert.deepEqual(state,[mode,time,true,0]);
    };
    await ready(fort,"stream",11.5);
    if(arg.renderers&&!arg.software){
        const stats=await fort.evaluate(async()=>{
            const {e,inputs}=film;
            const selector=inputs.get("geometry-raster");
            if(!selector)throw Error("Missing page renderer selector for "+e.backend);
            selector.value="combined";
            selector.dispatchEvent(new Event("change"));
            film.draw(0);
            await e.device.gpu.queue.onSubmittedWorkDone();
            if(e.device.error)throw Error(e.device.error);
            const jobs=e.gpuGeometryStats(),vis=e.visibilityBufferStats();
            return [e.backend,film.geometry.stats().path,jobs.active,jobs.depthActive,vis.active,
                jobs.candidates>0,film.time,film.paused];
        });
        assert.deepEqual(stats,["webgpu","combined",true,true,true,true,11.5,true]);
        console.log("OK WebGPU fort with hierarchical depth and visibility shading");
    }
    await back("upgrades/10");
    const pier=await play("upgrades/17","shot=6");
    await ready(pier,"stream",21);
    assert.equal(await pier.evaluate(()=>film.geometry.stats().mounted),6);
    await back("upgrades/17");
    for(const [i,name,eye] of [[2,"rowboat",[-260,8,-240]],[3,"shore",[147,5,-99]]]){
        const path="upgrades/17/"+i;
        const shot=await play(path,"look="+name);
        await ready(shot,"stream",0);
        assert.deepEqual(await shot.evaluate(()=>[film.mode,film.e.camera.slice(0,3)]),[2,eye]);
        await shot.locator("#effects").click();
        await shot.locator("#fx-geometry").selectOption("roots");
        await ready(shot,"roots",0);
        await shot.locator("#fx-geometry").selectOption("pages");
        await ready(shot,"pages",0);
        await shot.evaluate(()=>film.change(1));
        assert.deepEqual(await shot.evaluate(()=>[film.mode,film.time,
            document.body.classList.contains("original")]),[0,4,false]);
        await back(path);
    }
    await p.setViewportSize({width:390,height:809});
    const jetty=await play("upgrades/10/2","geometry=stream");
    await ready(jetty,"stream",20.25);
    await back("upgrades/10/2");
    assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth),390);

    await open("run/smugglers-cove/compact/pages/3/11.5/traversal");
    const streamed=await screen("demand=traversal");
    await ready(streamed,"pages",11.5);
    if(arg.renderers&&!arg.software){
        await streamed.waitForFunction(()=>film.geometry.stats().demand==="traversal"&&
            film.e.gpuGeometryStats().traversal?.active);
        await open("run/lower-sector/compact/1/rain/hierarchical");
        const street=await screen("rays=hierarchical");
        await street.waitForFunction(()=>window.film?.e.hierarchicalReflectionStats?.().active);
        assert.equal(await street.evaluate(()=>film.inputs.get("hierarchical").checked),true);
        await street.evaluate(()=>{
            const control=film.inputs.get("hierarchical");
            control.click();
            film.draw(0);
        });
        assert.equal(await street.evaluate(()=>film.e.hierarchicalReflectionStats().enabled),false);
    }
    await open("run/lower-sector/compact/2/day/coverage");
    const lower=await screen("lighting=coverage");
    await lower.waitForFunction(()=>window.film?.inputs.get("cache-view").value==="coverage");
    assert.equal(await lower.evaluate(()=>film.mode),1);
    if(arg.renderers&&!arg.software){
        // Enabling four transfers needs more frames than the ordinary
        // temporal settle. Opening the panel must keep the clock frozen.
        await open("run/lower-sector/compact/1/day/combined/4");
        const full=await screen("bounces=4");
        const settled=async(frame,count)=>{
            await frame.waitForFunction(n=>{
                const r=window.film?.e.lightingStats().radiosity;
                return r?.visible===n&&r.bounces===n&&!r.written;
            },count);
        };
        await settled(full,4);
        assert.equal(await full.evaluate(()=>film.e.lightingStats().transportLinks.ready),true);
        assert.deepEqual(await full.evaluate(()=>[
            film.paused,film.e.lightingStats().adaptiveProbes.active,film.e.renderGraphStats().active,
            film.e.hierarchicalReflectionStats().active,film.time
        ]),[true,true,true,true,0]);
        await full.locator("#effects").click();
        await full.locator("#fx-bounces").selectOption("2");
        await settled(full,2);
        await full.locator("#fx-lamp").selectOption("cyan");
        await settled(full,2);
        await full.locator("#fx-links").click();
        await full.waitForFunction(()=>!film.e.lightingStats().transportLinks.allocatedBytes);
        await full.locator("#fx-bounces").selectOption("0");
        assert.equal(await full.locator("#fx-links").isDisabled(),true);
        await full.locator("#fx-graph").click();
        await full.waitForFunction(()=>!film.e.renderGraphStats().active);
        assert.equal(await full.evaluate(()=>film.time),0);
        await p.locator("#renderer").selectOption("webgl2");
        const gl=await screen("backend=webgl2");
        await settled(gl,4);
        assert.equal(await gl.locator("#fx-links").count(),0);
        assert.deepEqual(await gl.evaluate(()=>[film.e.backend,film.e.lightingStats().adaptiveProbes.active,
            film.inputs.has("graph"),film.inputs.has("hierarchical")]),["webgl2",true,false,false]);
        await p.locator("#renderer").selectOption("auto");
        await open("run/lower-sector/compact/2/day/bounces/1");
        await settled(await screen("bounces=1"),1);
    }
    assert.deepEqual(errors,[]);
    console.log("PASS lighting and geometry deep links");
}finally{
    await browser?.close();
    server?.kill();
}
