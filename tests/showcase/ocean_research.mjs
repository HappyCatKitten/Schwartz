#!/usr/bin/env node
// Run against an agent-built HTML file or the actual deployed Ocean Research player.
import assert from "node:assert/strict";
import {mkdirSync} from "node:fs";
import {resolve,join} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
const {values:arg}=parseArgs({options:{
    player:{type:"string"},out:{type:"string"},backend:{type:"string",default:"webgpu,webgl2"},
    software:{type:"boolean"},original:{type:"boolean"}
}});
assert(arg.player,"--player expects the path or URL of the exported HTML");
const src=/^(file|https?):/.test(arg.player)?arg.player:pathToFileURL(resolve(arg.player)).href;
const kit=process.env.SCHWARTZ_PLAYWRIGHT;
const {chromium}=await import(kit?pathToFileURL(resolve(kit)).href:"playwright");
const browser=await chromium.launch({executablePath:process.env.CHROME_BIN||undefined,headless:true,
    args:["--enable-gpu","--enable-unsafe-webgpu","--ignore-gpu-blocklist",
        ...(arg.software?["--use-angle=swiftshader","--enable-unsafe-swiftshader"]:
            ["--enable-features=Vulkan","--use-angle=vulkan","--use-vulkan=native"])]});
const errors=[];
async function run(backend){
    const mobile=backend==="webgl2";
    const page=await browser.newPage({viewport:mobile?{width:390,height:844}:{width:1440,height:810},
        hasTouch:mobile,isMobile:mobile});
    page.setDefaultTimeout(arg.software?60000:20000);
    page.on("pageerror",err=>errors.push(String(err)));
    page.on("console",msg=>{if(msg.type()==="error")errors.push(msg.text().slice(0,200))});
    const save=async name=>{
        if(!arg.out)return;
        mkdirSync(arg.out,{recursive:true});
        await page.screenshot({path:join(arg.out,backend+"-"+name+".png")});
    };
    const load=async extras=>{
        const url=new URL(src);
        for(const [k,v] of Object.entries({backend,...extras}))url.searchParams.set(k,v);
        const response=await page.goto(url.href,{waitUntil:"domcontentloaded",timeout:60000});
        if(response)assert(response.ok(),response.status()+" at "+url.href);
        await page.waitForFunction(()=>window.film?.ready||window.schwartzError);
        const state=await page.evaluate(()=>{
            if(window.schwartzError)throw Error(window.schwartzError);
            return [film.engine.backend,film.simulation.ship.asset,film.engine.device.name,
                film.simulation.ship.triangles,film.simulation.preset];
        });
        console.log(state);
        assert.equal(state[0],backend);
        assert.equal(state[1]==="Sable",!arg.original);
        assert(state[3]>3000);
        return state[4];
    };
    const press=key=>page.keyboard.press(key);
    const click=async selector=>{
        // On a software renderer the first capture can outlast the HUD's
        // inactivity timer. Reveal it with a real tap before using its buttons.
        if(await page.locator("#hud.away").count()){
            const {width,height}=page.viewportSize();
            if(mobile)await page.touchscreen.tap(width/2,height/2);
            else await page.mouse.move(width/2,height/2);
            await page.waitForFunction(()=>!document.getElementById("hud").classList.contains("away"));
        }
        if(mobile)await page.tap(selector);
        else await page.click(selector);
    };
    const visible=async ()=>{
        const bad=await page.evaluate(()=>[...document.querySelectorAll("#hud button")].filter(b=>{
            const {left,right,top,bottom,width}=b.getBoundingClientRect();
            return width&&(left<0||top<0||right>innerWidth+.1||bottom>innerHeight+.1);
        }).map(b=>b.title||b.id||b.getAttribute("aria-label")));
        assert.deepEqual(bad,[]);
    };
    try{
        assert.equal(await load({}),0);
        await page.waitForFunction(()=>film.simulation.time>.2);
        await visible();await save("opening");
        await click("#pauseBtn");
        const t=await page.evaluate(()=>film.simulation.time);
        assert(await page.evaluate(()=>film.paused));
        for(const [key,id] of [[5,0],[6,1],[7,5],[8,2],[9,3],[0,4]]){
            if(mobile)await click('#sky [data-id="'+id+'"]');
            else await press(String(key));
            assert.equal(await page.evaluate(()=>film.simulation.preset),id);
            assert.equal(await page.locator("#sky .active").getAttribute("data-id"),String(id));
        }
        assert.equal(await page.evaluate(()=>film.simulation.time),t);
        await click("#lens");
        assert.equal(await page.evaluate(()=>film.mode),"follow");
        await click("#inspect");
        await page.waitForFunction(()=>document.querySelectorAll("#values dd").length===8);
        await page.locator("canvas").click({position:mobile?{x:305,y:575}:{x:1040,y:608}});
        await page.waitForFunction(()=>!document.getElementById("marker").hidden);
        await save("inspector");
        await press("Escape");await click("#help");
        await page.waitForSelector("#guide[open]");
        await page.selectOption("#quality","1");
        await page.uncheck("#bolts");
        await save("settings");await click("#close");
        await click("#pauseBtn");await click("#audio");
        await page.waitForFunction(()=>film.sound);
        await press("m");assert(!await page.evaluate(()=>film.sound));
        await click("#drive");await visible();
        assert(await page.evaluate(()=>film.driving));
        const start=await page.evaluate(()=>film.simulation.time);
        if(mobile){
            const rect=await page.locator('[aria-label="Ahead"]').boundingBox();
            const p={x:rect.x+rect.width/2,y:rect.y+rect.height/2};
            const session=await page.context().newCDPSession(page);
            await session.send("Input.dispatchTouchEvent",{type:"touchStart",touchPoints:[p]});
            await page.waitForSelector("#touch .down");
            await page.waitForFunction(t=>film.simulation.time>t+.45,start);
            await save("drive");
            await session.send("Input.dispatchTouchEvent",{type:"touchEnd",touchPoints:[]});
            await page.waitForFunction(()=>!document.querySelector("#touch .down"));
            await page.setViewportSize({width:844,height:390});await visible();await save("landscape");
        }else{
            await page.keyboard.down("w");await page.keyboard.down("d");
            await page.waitForFunction(t=>film.simulation.time>t+.6,start);
            await page.keyboard.up("d");await page.keyboard.up("w");
            await save("drive");
        }
        await press("Escape");assert(!await page.evaluate(()=>film.driving));
        await page.mouse.move(368,244);await page.mouse.down();await page.mouse.move(258,300,{steps:5});await page.mouse.up();
        assert.equal(await page.evaluate(()=>film.mode),"orbit");
        await press("r");assert(await page.evaluate(()=>film.mode==="director"&&film.tour&&!film.paused));
        assert.equal(await load({weather:"heavy-storm",camera:"survey",capture:1}),4);
        const stats=await page.evaluate(async()=>{
            const s=film.simulation,b=s.boat,e=film.engine;
            if(film.mode!=="survey"||film.tour)throw Error("Lost route options");
            s.reset(0);const initial=b.heading;
            for(let i=0;i<420;i++)s.step(1/60,1,i>100?.65:0);
            const turn=b.heading-initial,speed=b.speed;
            s.reset(0);
            b.position[0]=-24;b.position[2]=0;b.step(0,s.waveTime);
            let contact=0;
            for(let i=0;i<720;i++){s.step(1/60,1,0);if(s.grounded)contact++}
            film.frame(0);
            await e.device.gpu?.queue.onSubmittedWorkDone();
            if(e.device.error)throw Error(e.device.error.message);
            return {turn,speed,contact,x:b.position[0],island:s.ground(0,0),floor:s.ground(250,250)};
        });
        console.log(backend,stats);
        assert(stats.turn>.05&&stats.speed>1);
        assert(stats.island>4&&stats.floor<1);
        assert(stats.contact>0&&stats.x<-8);
        await save("grounding");
        await page.evaluate(()=>film.dispose());
        assert.deepEqual(errors,[]);
    }catch(error){await save("failed");throw error}
    finally{await page.close()}
}
try{for(const backend of arg.backend.split(","))await run(backend)}
finally{await browser.close()}
