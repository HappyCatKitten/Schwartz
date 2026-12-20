// Optional, host-side selection for explicitly profiled stationary workloads.
// Keep this separate from the SDK and the hot path. No downloads or adapter probes.
const modes=["indexed","visibility","hybrid"];
const keys=["adapter","browser","build","width","height","quality","workload"];
const matches=(a,b)=>a&&b&&keys.every(key=>a[key]===b[key]&&!!a[key]);
const fixed=reason=>({mode:"indexed",reason});
const median=values=>{
    const sorted=values.toSorted((a,b)=>a-b),mid=sorted.length>>>1;
    return (sorted[mid]+sorted[(sorted.length-1)>>>1])/2;
};

export function chooseRaster(evidence,context){
    if(!context?.hardware)return fixed("Software or unknown adapter");
    if(!Array.isArray(evidence)||evidence.length<3)return fixed("Need three measured launches");
    const seen=new Set();
    for(const run of evidence){
        if(!run?.hardware||!matches(context,run)||!run.launch||seen.has(run.launch))
            return fixed("Different workload, build, browser or adapter, or duplicate launch");
        seen.add(run.launch);
        if(!run.correct)return fixed("Output checks failed");
    }
    const cutout=!!context.cutout;
    const available=cutout?modes.slice(0,2):modes;
    const scores=[];
    for(const run of evidence){
        if(cutout!==run.cutout||!cutout&&!run.computeActive)return fixed("Unverified coverage path");
        if(!(run.batch>=6)||!Array.isArray(run.rounds)||run.rounds.length<6)
            return fixed("Insufficient queue measurements");
        const visits=new Set();
        for(const round of run.rounds){
            if(!Array.isArray(round)||round.length!==available.length||
               available.some(mode=>!round.some(sample=>sample.mode===mode))||
               round.some(sample=>!Number.isFinite(sample.wallMs)||sample.wallMs<=0))
                return fixed("Incomplete timing round");
            visits.add(round.map(sample=>sample.mode).join("/"));
        }
        if(visits.size<(cutout?2:6))return fixed("Unbalanced timing order");
        scores.push(Object.fromEntries(available.map(mode=>[mode,run.rounds.map(round=>
            round.find(sample=>sample.mode===mode).wallMs)])));
    }
    for(const mode of available.slice(1)){
        const beats=(a,b)=>median(a)<=.95*median(b)&&a.filter((t,i)=>t<b[i]).length>=a.length*2/3;
        if(scores.every(series=>available.every(other=>other===mode||beats(series[mode],series[other]))))
            return {mode,reason:"Verified queue advantage in each measured launch"};
    }
    return fixed("No repeatable end-to-end win");
}

export function applyRaster(engine,evidence,context){
    const actual={...context,adapter:engine.device.name,width:engine.canvas.width,
        height:engine.canvas.height,quality:engine.quality,
        cutout:engine.modules.includes("surfaces")||engine.modules.includes("flora")};
    const decision=engine.backend==="webgpu"&&engine.setVisibilityBuffer?
        chooseRaster(evidence,actual):fixed("Hardware visibility unavailable");
    engine.setMicroTriangles?.(decision.mode==="hybrid");
    engine.setVisibilityBuffer?.(decision.mode!=="indexed");
    return decision;
}
