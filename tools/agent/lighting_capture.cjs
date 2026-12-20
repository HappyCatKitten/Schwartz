// Capture the current project in scene-linear HDR. Reuse the same cube
// orientations, depth convention and prefilter as the Lower Sector baker.
'use strict';
const fs = require('node:fs');
const {start} = require('./browser.cjs');

async function bake({html,destination,position,edge,samples}) {
    const {layout,header} = await import('../../examples/showcase/bake/reflections/bake.mjs');
    const {setupCapture} = await import('../../examples/showcase/bake/reflections/capture.mjs');
    const {browser,page,errors} = await start({html,width:edge,height:edge});
    try {
        const {bounds,eye} = await page.evaluate(()=>{
            const {engine,scene}=window.schwartz;
            window.film={e:engine};  // capture.mjs expects the film interface
            return {bounds:scene.bounds,eye:engine.camera.slice(0,3)};
        });
        // Use the authored eye by default so the probe stays out of the
        // subject. Enclose the visible scene plus a small parallax margin.
        const center=position ?? eye;
        const half=center.map((x,i)=>Math.max(1,Math.abs(bounds[0][i]-x),Math.abs(bounds[1][i]-x))*1.12);
        const probe={name:'Scene',center,half,radius:1.35*Math.hypot(...half),fade:.25};
        const levels=layout(edge);
        const info=await page.evaluate(setupCapture,{edge,scale:1,samples,layout:levels});
        const data=Buffer.from(await page.evaluate(p=>window.captureProbe(p),center),'base64');
        if(errors.length) throw Error(errors.join('; '));
        if(data.length!==48*(edge+4)**2) throw Error('Invalid capture size');
        let peak=0, nearby=0;
        for(let face=0;face<6;face++) {
            const x0=2+(face%3)*(edge+4),y0=2+Math.floor(face/3)*(edge+4);
            for(let y=y0;y<y0+edge;y++) for(let x=x0;x<x0+edge;x++) {
                const offset=4*(y*6*(edge+4)+x);
                peak=Math.max(peak,data[offset],data[offset+1],data[offset+2]);
                if(data[offset+3]<255) nearby++;
            }
        }
        if(!peak) throw Error('Probe sees no radiance. Check lighting and move the capture outside geometry.');
        const bytes=Buffer.concat([header([probe],edge),data]);
        fs.writeFileSync(destination,bytes);
        return {...info,position:center,edge,samples,faces:6,levels:levels.length,
            bytes:bytes.length,nearbyPixels:nearby,
            warnings:nearby?[]:['Only distant radiance was captured. Choose a position within 64 m of the scene.']};
    } finally {await browser.close()}
}

bake(JSON.parse(fs.readFileSync(0,'utf8'))).then(stats=>console.log(JSON.stringify(stats)))
    .catch(error=>{console.error(error.message);process.exitCode=1;});
