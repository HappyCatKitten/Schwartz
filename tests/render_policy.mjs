// Each adjacent pair tests the same loop in either order. Keep the original
// path if the median suggests a win driven by a minority of noisy trials.
export function chooseMode(rows,key="enabled"){
    const median=values=>{
        values.sort((a,b)=>a-b);
        const mid=Math.floor(values.length/2);
        return (values[mid]+values[values.length-1-mid])/2;
    };
    const count=rows[0]?.cpu_ms?.count;
    const mode=enabled=>{
        const cases=rows.filter(row=>row?.[key]===enabled);
        if(!cases.length||!Number.isSafeInteger(count)||count<=0||cases.some(r=>
            [r.cpu_ms,r.gpu_ms].some(m=>m?.count!==count||!Number.isFinite(m.p95)||m.p95<=0)))return null;
        const cpuP95=median(cases.map(r=>r.cpu_ms.p95)),gpuP95=median(cases.map(r=>r.gpu_ms.p95));
        return {cpuP95,gpuP95,bottleneckP95:Math.max(cpuP95,gpuP95)};
    };
    const off=mode(false),on=mode(true);
    const invalid={off,on,complete:false,paired:null,enabled:false};
    if(!off||!on||rows.length%2)return invalid;
    const cost=row=>Math.max(row.cpu_ms.p95,row.gpu_ms.p95);
    const deltas=[];
    for(let i=0;i<rows.length;i+=2){
        const a=rows[i],b=rows[i+1];
        if(typeof a?.[key]!=="boolean"||typeof b?.[key]!=="boolean"||
           a[key]===b[key]||a.run!==b.run)return invalid;
        deltas.push(a[key]?cost(a)-cost(b):cost(b)-cost(a));
    }
    const pairs=deltas.length,wins=deltas.filter(delta=>delta<0).length;
    const paired={pairs,wins,medianDeltaMs:median(deltas)};
    return {off,on,complete:true,paired,enabled:wins>pairs/2&&on.bottleneckP95<off.bottleneckP95};
}
