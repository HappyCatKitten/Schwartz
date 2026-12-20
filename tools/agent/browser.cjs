// CLI subprocess. The toolkit only opens a standalone file it built itself.
'use strict';
const fs = require('node:fs');
const {join, resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const {spawn} = require('node:child_process');
const {once} = require('node:events');
const {randomUUID} = require('node:crypto');
const configure = require('./browser_runtime.cjs');

function check(ok, message) {
    if (!ok) throw Error(message);
}

function validate(request) {
    const {mode,html,output} = request;
    check(['inspect','benchmark','record','playtest'].includes(mode), 'Unknown browser mode.');
    check(typeof html==='string' && fs.statSync(html).isFile(), 'Missing compiled file.');
    check(typeof output==='string' && output, 'Missing output directory.');
    for (const [k,min,max,defaultValue] of [
        ['width',64,4096,960], ['height',64,4096,540], ['angles',1,72,8],
        ['fps',1,60,24], ['frames',1,2048,120]
    ]) {
        const n = request[k] ??= defaultValue;
        check(Number.isInteger(n) && n>=min && n<=max, k+' must be an integer in '+min+'..'+max);
    }
    request.seconds ??= 6;
    if (mode==='record') {
        check(!(request.width%2 || request.height%2), 'H.264 requires even width and height.');
        check(Number.isFinite(request.seconds) && request.seconds>=0.1 && request.seconds<=120,
            'Duration must be between 0.1 and 120 seconds.');
    }
    if (request.targetFps!=null) {
        check(Number.isFinite(request.targetFps) && request.targetFps>0, 'targetFps must be positive.');
    }
    request.elevation ??= 18;
    request.camera ??= 'orbit';
    request.view ??= 'beauty';
    request.light ??= 'scene';
    check(request.view!=='wireframe' || mode==='inspect' || mode==='record',
        'Use wireframe with inspect or record.');
    check(Number.isFinite(request.elevation) && Math.abs(request.elevation)<=89, 'Use an elevation of -89 to 89 degrees.');
    check(['orbit','scene'].includes(request.camera), 'Use orbit or scene camera.');
    check(['day','night','scene'].includes(request.light), 'Use day, night or scene lighting.');
    fs.mkdirSync(output, {recursive:true});
}

function chromium() {
    try { return require('playwright').chromium; }
    catch {
        try { return require('playwright-core').chromium; }
        catch { throw Error('Install Playwright for Node with npm install playwright and npx playwright install chromium.'); }
    }
}

async function start(request) {
    const runtime = chromium();
    const executablePath = process.env.CHROME_BIN ||
        [runtime.executablePath(), '/usr/bin/chromium', '/usr/bin/google-chrome',
            '/usr/bin/brave-browser', '/usr/bin/chromium-browser'].find(f=>fs.existsSync(f));
    const gpu = process.env.SCHWARTZ_GPU || 'auto';
    check(['auto','software','hardware'].includes(gpu), 'SCHWARTZ_GPU must be auto, software or hardware.');
    const modes = gpu==='auto' ? ['hardware','software'] : [gpu];
    const failures = [];
    for (const method of modes) {
        const args = ['--disable-dev-shm-usage','--enable-gpu','--disable-background-networking'];
        if (method==='software') args.push('--use-angle=swiftshader','--enable-unsafe-swiftshader');
        else if (process.platform==='linux') args.push('--use-angle=vulkan','--enable-features=Vulkan',
            '--disable-vulkan-surface','--ignore-gpu-blocklist');
        let browser;
        try {
            browser = await runtime.launch({executablePath, headless:true, args});
            const page = await browser.newPage({viewport:{width:request.width,height:request.height},
                serviceWorkers:'block', deviceScaleFactor:1});
            const errors = [];
            page.on('pageerror', err=>errors.push(err.message));
            page.on('console', m=>{
                if (m.type()==='error') errors.push(m.text().slice(0,600));
            });
            await page.route(/^https?:/, route=>route.abort());
            await page.goto(pathToFileURL(resolve(request.html)).href+'?agent',{timeout:60000});
            await page.waitForFunction(()=>window.schwartz?.engine || window.schwartzError, null, {timeout:60000});
            const info = await page.evaluate(()=>{
                if (window.schwartzError) throw Error(String(window.schwartzError));
                const {engine:e} = window.schwartz;
                if (!e.device?.gl) throw Error('This runner requires the WebGL 2 backend.');
                return {device:e.device.name, hdr:e.device.hdr};
            });
            if (method==='hardware' && gpu==='hardware') {
                check(!/swiftshader|llvmpipe|softpipe|software/i.test(info.device), 'Hardware rendering is unavailable.');
            }
            return {browser,page,errors,info};
        } catch (error) {
            await browser?.close().catch(()=>{});
            const reason=error.message.split('\n').filter((s,i)=>i===0||/fatal|permission denied/i.test(s));
            failures.push(method+': '+reason.slice(0,2).join(' ').slice(0,900));
        }
    }
    throw Error('Could not launch the standalone build. Check CHROME_BIN and WebGL 2. '+failures.join('; '));
}

// The browser returns a PNG immediately after the draw. This works even when
// preserveDrawingBuffer is false. Feeding FFmpeg a pipe avoids a frame directory.
async function record(page,r) {
    const frames = Math.max(1,Math.round(r.seconds*r.fps));
    const temp = join(r.output,'.'+randomUUID()+'.mp4');
    const encoder = spawn(process.env.FFMPEG_BIN || 'ffmpeg',[
        '-nostdin','-v','error','-f','image2pipe','-framerate',String(r.fps),'-vcodec','png',
        '-i','pipe:0','-an','-vf','scale=out_color_matrix=bt709:out_range=tv,format=yuv420p',
        '-c:v','libx264','-threads','4','-preset','fast','-crf','16','-movflags','+faststart',
        '-colorspace','bt709','-color_primaries','bt709','-color_trc','bt709',temp
    ],{stdio:['pipe','ignore','pipe']});
    let message='',problem;
    encoder.stderr.on('data', b=>message=(message+b).slice(-2000));
    encoder.stdin.on('error', e=>{problem=e;});
    const ended = once(encoder,'close').catch(e=>{problem=e;return [-1];});
    try {
        await once(encoder,'spawn');
        for (let i=0;i<frames;i++) {
            const image = await page.evaluate(([i,n])=>window.captureAgent.movie(i,n),[i,frames]);
            if (problem || encoder.stdin.destroyed) throw problem || Error('Video encoder closed.');
            await new Promise((ok,no)=>encoder.stdin.write(Buffer.from(image,'base64'),e=>e?no(e):ok()));
        }
        encoder.stdin.end();
        const [code] = await ended;
        check(code===0 && fs.statSync(temp).size>0,'FFmpeg could not finish the movie.');
        fs.renameSync(temp,join(r.output,'film.mp4'));
        return {files:['film.mp4'],frames,fps:r.fps,seconds:frames/r.fps};
    } catch (error) {
        encoder.kill();
        await ended;
        throw Error('Recording failed. '+error.message+' '+message);
    } finally {
        fs.rmSync(temp,{force:true});
    }
}

async function run(r) {
    validate(r);
    const {page,browser,errors,info} = await start(r);
    try {
        await page.evaluate(configure,r);
        if (r.mode==='benchmark'||r.view==='wireframe') await page.evaluate(require('./browser_trace.cjs'));
        let result;
        if (r.mode==='inspect') {
            const files=[], shots=[];
            const count = r.camera==='scene'?1:r.angles;
            for (let i=0;i<count;i++) {
                const {png,...meta} = await page.evaluate(i=>window.captureAgent.still(i),i);
                const name = 'angle-'+String(i+1).padStart(2,'0')+'.png';
                const temp=join(r.output,'.'+randomUUID()+'.png');
                try {
                    fs.writeFileSync(temp,Buffer.from(png,'base64'),{flag:'wx'});
                    fs.renameSync(temp,join(r.output,name));
                } finally { fs.rmSync(temp,{force:true}); }
                files.push(name);
                shots.push({file:name,...meta});
            }
            result = {files,shots,view:r.view,light:r.light,camera:r.camera,focus:r.focus??null};
            if(r.physicsPreview) {
                const {png,...probe}=await page.evaluate(()=>window.captureAgent.physicsPreview());
                fs.writeFileSync(join(r.output,'simulation.png'),Buffer.from(png,'base64'),{flag:'wx'});
                result.physics=probe;
                files.push('simulation.png');
            }
        } else if (r.mode==='record') {
            result = await record(page,r);
        } else if (r.mode==='benchmark') {
            result = await page.evaluate(()=>window.captureAgent.benchmark());
        } else {
            result = await page.evaluate(()=>window.captureAgent.playtest());
        }
        check(!errors.length,errors.slice(0,3).join('; '));
        return {mode:r.mode,width:r.width,height:r.height,files:[],...info,...result};
    } finally { await browser.close(); }
}

if (require.main===module) {
    Promise.resolve().then(()=>run(JSON.parse(fs.readFileSync(process.argv[2],'utf8'))))
        .then(result=>{
            console.log(JSON.stringify(result));
            if (result.passed===false) process.exitCode=1;
        }).catch(error=>{
            console.error(error.message);
            console.log(JSON.stringify({error:error.message,passed:false}));
            process.exitCode=2;
        });
}
module.exports={run,start};
