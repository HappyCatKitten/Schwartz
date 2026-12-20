#!/usr/bin/env node
// Offline Lower Sector radiance capture. See README.md for full instructions.
import {mkdir,readFile,rename,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {pathToFileURL} from "node:url";
import {parseArgs} from "node:util";
import {setupCapture} from "./capture.mjs";

export function layout(edge) {
    if(![128,192,256].includes(edge)) throw Error("Use edge 128, 192 or 256.");
    const x=3*(edge+4), last=x+3*(edge/2+4);
    return [0,.16,.29,.43,.59,.78].map((roughness,i)=>({
        roughness,side:edge>>i,x:i===0?0:i<4?x:last,
        y:[0,0,edge+8,edge*1.5+16,0,edge/8+8][i]
    }));
}

export function probes(scene) {
    const list=scene.actors.filter(a=>a.cls==="SphereReflectionCapture"&&a.visible).map(a=>{
        const [x,y,z]=a.p;
        const radius=a.bounds[1][0]/100;
        // Bound each authored sphere by the nearest street walls, floor
        // and cross street for parallax correction.
        return {name:a.name,center:[x/100,z/100,y/100],radius,half:[9,z/100,12],fade:.4};
    });
    if(list.length!==3)throw Error("Expected three visible Lower Sector reflection captures.");
    // The exported probes sit several metres above the road. Add local
    // viewpoints near the garage, wet street and elevated bridge.
    return list.concat([
        {name:"Intersection",center:[-8,1.65,-8.4],radius:13,half:[8,1.65,9],fade:.35},
        {name:"Garage",center:[-2.5,2.4,-1.2],radius:9.5,half:[4,2.4,6],fade:.35},
        {name:"Street",center:[-7.8,1.8,10.5],radius:15,half:[8,1.8,11],fade:.35},
        {name:"Bridge",center:[-9.5,10.6,17.1],radius:17,half:[7,8.5,10],fade:.35}
    ]);
}

export function header(records,edge) {
    if(records.length<1||records.length>8)throw Error("Expected one to eight probes.");
    const bytes=Buffer.alloc(16+records.length*32);
    bytes.write("SCRE");
    bytes.writeUInt32LE(1,4);
    bytes.writeUInt32LE(records.length,8);
    bytes.writeUInt32LE(edge,12);
    for(const [i,p] of records.entries()) {
        const values=[...p.center,p.radius,...p.half,p.fade];
        if(values.length!==8||!values.every(v=>Number.isFinite(v)&&Number.isFinite(Math.fround(v)))||
            Math.fround(Math.min(p.radius,...p.half))<=0||
            p.fade<0||p.fade>1)
            throw Error("Invalid probe "+p.name);
        values.forEach((v,j)=>bytes.writeFloatLE(v,16+32*i+4*j));
    }
    return bytes;
}

function inspect(data,edge,levels) {
    const width=6*(edge+4), height=2*(edge+4);
    if(data.length!==4*width*height)throw Error("Incomplete probe.");
    return levels.map(({x,y,side})=>{
        let sum=0,peak=0,clipped=0,depth=0,nearest=255;
        const count=6*side*side;
        for(let face=0;face<6;face++) {
            const u=x+2+(face%3)*(side+4),v=y+2+Math.floor(face/3)*(side+4);
            let facePeak=0;
            for(let j=0;j<side;j++)for(let i=0;i<side;i++) {
                const b=4*((v+j)*width+u+i);
                const m=Math.max(data[b],data[b+1],data[b+2]);
                facePeak=Math.max(facePeak,m);
                if(m===255)clipped++;
                sum+=(2**(11*m/255)-1)/32;
                depth+=data[b+3];
                nearest=Math.min(nearest,data[b+3]);
            }
            if(!facePeak||!nearest)throw Error("Missing lighting or radial depth on face "+face);
            peak=Math.max(peak,facePeak);
        }
        return {meanPeak:sum/count,peak:(2**(11*peak/255)-1)/32,clipped,
                meanDepth:64*depth/(count*255),nearest:64*nearest/255};
    });
}

async function bake(browser,source,options,probes,preset) {
    const url=new URL(source);
    url.searchParams.set("capture","reflections");
    url.searchParams.set("camera","1");
    url.searchParams.set("quality","full");
    url.searchParams.set("light",preset);
    const page=await browser.newPage();
    page.on("pageerror",e=>console.error(e.message));
    page.on("console",m=>{if(m.type()==="error")console.error(m.text())});
    try {
        await page.goto(url.href,{waitUntil:"domcontentloaded",timeout:120000});
        await page.waitForFunction(()=>window.film||document.querySelector("#progress")?.hidden,null,{timeout:120000});
        const problem=await page.evaluate(()=>window.film?null:document.querySelector("#state")?.textContent);
        if(problem)throw Error(problem);
        const info=await page.evaluate(setupCapture,options);
        console.log(preset,info);
        const chunks=[header(probes,options.edge)];
        const records=[];
        for(const probe of probes) {
            const data=Buffer.from(await page.evaluate(p=>window.captureProbe(p),probe.center),"base64");
            const levels=inspect(data,options.edge,options.layout);
            chunks.push(data);
            records.push({...probe,levels});
            console.log(preset,probe.name,levels[0].meanPeak.toFixed(4),"nearest",levels[0].nearest.toFixed(2));
        }
        return {data:Buffer.concat(chunks),info:{...info,...options,preset,records}};
    } finally {await page.close()}
}

async function main() {
    const {values:args}=parseArgs({options:{
        url:{type:"string"},scene:{type:"string"},output:{type:"string"},
        preset:{type:"string",default:"both"},edge:{type:"string",default:"192"},
        scale:{type:"string",default:"4"},samples:{type:"string",default:"1024"},
        browser:{type:"string"},playwright:{type:"string"},vulkan:{type:"boolean"}
    }});
    if(!args.url||!args.scene||!args.output)throw Error("Supply --url <scene page> --scene <lab/scene.json> --output <directory>");
    const edge=Number(args.edge),scale=Number(args.scale),samples=Number(args.samples);
    if(![1,2,4].includes(scale)||!Number.isInteger(samples)||samples<16||samples>4096)
        throw Error("Use scale 1, 2 or 4 and 16 to 4096 samples.");
    const options={edge,scale,samples,layout:layout(edge)};
    const presets=args.preset==="both"?["day","night"]:[args.preset];
    if(!presets.every(p=>["day","night"].includes(p)))throw Error("Use preset day, night or both.");
    const locations=probes(JSON.parse(await readFile(args.scene,"utf8")));
    await mkdir(args.output,{recursive:true});
    const {chromium}=await import(args.playwright?pathToFileURL(args.playwright).href:"playwright");
    const flags=["--enable-gpu","--disable-dev-shm-usage"];
    if(args.vulkan)flags.push("--use-angle=vulkan","--enable-features=Vulkan","--disable-vulkan-surface");
    const browser=await chromium.launch({executablePath:args.browser,headless:true,args:flags});
    try {
        for(const preset of presets){
            const {data,info}=await bake(browser,args.url,options,locations,preset);
            const base=join(args.output,preset);
            await writeFile(base+".json",JSON.stringify(info,null,2)+"\n");
            await writeFile(base+".scre.tmp",data);
            await rename(base+".scre.tmp",base+".scre");
            console.log(base+".scre",data.length);
        }
    } finally {await browser.close()}
}
if(process.argv[1]&&import.meta.url===pathToFileURL(process.argv[1]).href)await main();
