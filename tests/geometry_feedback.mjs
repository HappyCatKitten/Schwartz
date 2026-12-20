// End-to-end page demand on a real WebGPU adapter. The local archive reader
// counts only ranges requested by the engine, not the test runner's fixture.
// node tests/geometry_feedback.mjs [--hardware] [SDK.mjs]
import {execFileSync} from "node:child_process";
import {mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {fileURLToPath,pathToFileURL} from "node:url";

const {SCHWARTZ_PLAYWRIGHT,CHROME_BIN,PYTHON}=process.env;
const {chromium}=await import(SCHWARTZ_PLAYWRIGHT?
    pathToFileURL(resolve(SCHWARTZ_PLAYWRIGHT)).href:"playwright");
const root=fileURLToPath(new URL("../",import.meta.url));
const args=process.argv.slice(2),hardware=args.includes("--hardware");
const bundle=args.find(arg=>!arg.startsWith("--"));
const scratch=mkdtempSync(join(tmpdir(),"schwartz-feedback-"));
const sdk=bundle?resolve(bundle):join(scratch,"sdk.mjs");

async function exercise(){
    const {createEngine}=await import("/sdk.mjs");
    const {readFrame}=await import("/frames.mjs");
    const archive=new Uint8Array(await (await fetch("/outcrop.scmesh")).arrayBuffer());
    const check=(ok,message)=>{if(!ok)throw Error(message)};
    const canvas=Object.assign(document.createElement("canvas"),{width:464,height:256});
    const e=await createEngine(canvas,0,{backend:"webgpu"});
    const jobs=e.device.geometryJobs,queue=e.device.gpu.queue;
    const front=[0,100,14,0,0,60],back=[0,100,-14,Math.PI,0,60];
    const report={device:e.device.name,cases:{}};
    const same=(a,b)=>a.length===b.length&&a.every((v,i)=>v===b[i]);
    function draw(){
        e.draw(0);
        const c=e.geometryStats(),g=e.gpuGeometryStats(),f=g.feedback;
        check(!e.device.error&&!c.faults&&!c.lastError&&!f.error,"GPU or page failure "+(f.error||c.lastError||e.device.error));
        check(c.resident<=c.budget.pages&&c.gpuBytes<=c.budget.bytes,"Cache budget");
        check(c.pending<=32&&f.inFlight<=3&&f.workspaceBytes<=65536,"Unbounded feedback");
        check(!g.rejected&&g.active,"Expected an indirect pass "+JSON.stringify(g));
        return c;
    }
    async function settle(key){
        let stable=0;
        const initial=e.geometryStats().received;
        const start=e.gpuGeometryStats().feedback.totalBytes;
        for(let frame=1;frame<=180;frame++){
            const c=draw();
            stable=c.pending||c.requested||c.fallbacks?0:stable+1;
            if(stable>=3){
                // Refinement may take a different number of frames. Seed the
                // same reflection and dither phase for the colour comparison.
                e.api.rewind_effects();
                e.reset=true;
                draw();
                const rgba=await readFrame(e);
                const cut=await e.readGpuGeometry();
                check(!cut.feedback.fallback,"Unexpected readback fallback");
                report.cases[key]={frames:frame,bytes:c.received-initial,
                    feedbackBytes:cut.feedback.totalBytes-start,pages:cut.pages,occluded:cut.occluded};
                return {rgba,cut,...report.cases[key]};
            }
            await queue.onSubmittedWorkDone();
            await new Promise(resolve=>setTimeout(resolve,0));
        }
        throw Error("No convergence in "+key+" "+JSON.stringify(e.gpuGeometryStats()));
    }
    function configure(enabled,camera,errorPx=0){
        e.setGeometryFeedback(enabled);
        e.setGeometryMode(true,false,true);
        e.setGeometryBudget({pages:256,triangles:270000,errorPx,uploads:8,transferBytes:49152});
        e.camera=camera.slice();e.reset=true;
    }
    try{
        check(!e.gpuGeometryStats().feedback.enabled,"Feedback should be opt-in");
        let rejected=false;
        try{e.setGeometryFeedback(1)}catch(error){rejected=error instanceof TypeError}
        check(rejected,"Bad boolean accepted");
        // A catalog build otherwise starts in a populated, animated world.
        e.preset?.(3);
        e.quality=2;e.resolution=1;e.taa=false;
        // The wall must reach the GPU. A complete game can also reject
        // the rock earlier with the optional CPU occlusion pass.
        e.setOcclusion?.(false);
        e.setShadowPages?.(false);
        e.setExposure?.(null);
        e.setRenderScale?.(100);
        e.setGpuGeometry(true,true);
        const title=await e.mountGeometry(1,archive);
        report.initialBytes=title.initialBytes;
        e.actors=[];
        const rock=e.createActor(101,[0,99,0]);
        rock.splice(9,10,3,3,3,.56,.11,.08,.72,.08,.54,-1);
        e.addActor(rock);
        const wall=e.createActor(0,[0,100,4]);
        wall.splice(9,10,14,10,.2,.08,.26,.45,.72,.08,.54,-1);
        e.addActor(wall);e.updateActors();
        configure(false,front);
        const hidden=await settle("ordinaryCovered");
        check(hidden.bytes>0&&hidden.pages===0&&hidden.occluded>0,"Test wall did not occlude");
        configure(true,front);
        const suppressed=await settle("feedbackCovered");
        check(!suppressed.bytes&&suppressed.feedbackBytes>0&&suppressed.occluded===1,
            "An occluded root requested children "+JSON.stringify(report));
        check(same(hidden.rgba,suppressed.rgba),"Suppression changed the image");
        // Current depth must win over the completed readbacks of a hidden root.
        e.camera=back.slice();e.reset=true;
        const revealed=await settle("feedbackRevealed");
        check(revealed.pages>1&&revealed.bytes>0,"Did not refine after a camera cut");
        configure(false,back);
        const reference=await settle("ordinaryRevealed");
        check(same(revealed.rgba,reference.rgba),"Different settled cut after reveal");
        // The CPU guard band admits this split, but the selected root already
        // satisfies the GPU's requested error at the exact projected size.
        configure(false,back,9.6);
        const margin=await settle("ordinaryGuardBand");
        configure(true,back,9.6);
        const exact=await settle("feedbackGuardBand");
        check(margin.bytes>0&&!exact.bytes&&exact.pages===1&&same(exact.rgba,margin.rgba),
            "Exact error gate failed "+JSON.stringify(report));
        // Do not yield to browser callbacks. Three copies may be in flight.
        // Subsequent frames must skip readback, then resume CPU streaming.
        configure(true,back);
        for(let i=0;i<5;i++)draw();
        const pressure=e.gpuGeometryStats().feedback;
        check(pressure.inFlight===3&&pressure.dropped>0,"Expected a full asynchronous ring");
        for(let i=0;i<6;i++)draw();
        check(e.gpuGeometryStats().feedback.fallbacks>0&&e.geometryStats().pending>0,
            "A stalled readback prevented progress");
        e.setGeometryFeedback(false);
        check(!e.gpuGeometryStats().feedback.workspaceBytes,"Disabling leaked feedback buffers");
        await queue.onSubmittedWorkDone();
        await new Promise(resolve=>setTimeout(resolve,0));
        // A new mount must not pick up a stale priority for the same slot.
        const replacement=await e.mountGeometry(1,archive);
        check(replacement.generation!==title.generation,"Stale mount");
        configure(true,front);
        const remounted=await settle("remounted");
        check(!remounted.bytes&&remounted.occluded===1,"Readback crossed a mount");
        check(!e.device.error,"Unexpected validation failure");
        report.feedback=e.gpuGeometryStats().feedback;
        return report;
    }finally{
        e.dispose();
        check(!jobs.stats().workspaceBytes,"Geometry workspace leak");
    }
}

try{
    if(!bundle)execFileSync(PYTHON||"python3",["build.py","--modules","geometry_feedback",
        "--sdk-only","--sdk",sdk],{cwd:root});
    const options=["--ignore-gpu-blocklist","--enable-gpu","--use-angle=vulkan","--enable-features=Vulkan",
        "--disable-vulkan-surface","--enable-unsafe-webgpu"];
    if(!hardware)options.push("--enable-unsafe-swiftshader","--use-vulkan=swiftshader");
    const browser=await chromium.launch({executablePath:CHROME_BIN,args:options});
    try{
        const page=await browser.newPage();
        const files={"/sdk.mjs":sdk,"/frames.mjs":join(root,"tests/webgpu_web.mjs"),
            "/outcrop.scmesh":join(root,"games/windward/outcrop.scmesh")};
        await page.route("http://127.0.0.1/**",r=>{
            const name=new URL(r.request().url()).pathname;
            const file=files[name],contentType=name.endsWith(".mjs")?"text/javascript":"application/octet-stream";
            return r.fulfill(file?{contentType,path:file}:{contentType:"text/html",body:"<html/>"});
        });
        await page.goto("http://127.0.0.1/");
        console.log("WebGPU feedback passed",JSON.stringify(await page.evaluate(exercise)));
    }finally{await browser.close()}
}finally{rmSync(scratch,{recursive:true,force:true})}
