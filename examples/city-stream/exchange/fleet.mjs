// The avenue has a green wave in both directions. Each lane uses one speed
// and a bounded headway variation, so the cars cannot catch one another.
export function makeFleet(report){
    if(report.fixture!=="exchange"||!report.fleet?.length)return null;
    const pool=report.fleet,extent=report.blocks*60,span=2*extent;
    const wrap=x=>x-span*Math.floor((x+extent)/span);
    const cars=[];
    let seed=4471;
    function next(){
        seed=(Math.imul(seed,1664525)+1013904223)>>>0;
        return seed/4294967296;
    }
    for(const direction of [1,-1]){
        for(let lane=0;lane<4;lane++){
            const n=Math.floor(span/[29,22,18,24][lane]);
            const gap=span/n, phase=next()*gap;
            const speed=14.1-lane*2.08+next()*1.14;
            for(let i=0;i<n;++i){
                const x=direction*(5.2+lane*3.46+(next()-.5)*.49);
                const z0=(i+(next()-.5)*.55)*gap+phase;
                const id=next()<.086 ? pool[5] : pool[Math.floor(next()*pool.length)];
                const tint=.69+next()*.48;
                cars.push({id,x,z0,speed:-direction*speed,direction,tint});
            }
        }
    }
    // Each commuter train is six coupled carriages. Lateral offset and deck
    // height come from the cooked track model, including the rail head.
    const rail=report.rail,trains=[];
    if(rail){
        const loops=Math.max(1,Math.floor(span/456));
        for(const direction of [1,-1]){
            for(let k=0;k<loops;k++){
                const x=k*span/loops+(direction===1?-8:175);
                for(let j=0;j<6;j++){
                    trains.push({id:rail.id,x:x-18*direction*(j-2.5),speed:direction*19.4,
                        z:rail.z+direction*rail.offset});
                }
            }
        }
    }
    const rows=new Float32Array(Math.min(4096,cars.length+trains.length)*16);
    return function traffic(engine,seconds){
        const [cx,cy,cz]=engine.camera;
        let i=0;
        for(const car of cars){
            const z=wrap(car.z0+car.speed*seconds);
            const distance=(cx-car.x)**2+cy*cy+(cz-z)**2;
            if(distance>378**2)continue;
            rows[i]=car.id;
            rows[i+3]=420;
            rows[i+4]=car.x;
            rows[i+5]=0;
            rows[i+6]=z;
            rows[i+8]=Number(car.direction<0);
            rows[i+10]=Number(car.direction>0);
            rows[i+11]=rows[i+12]=rows[i+13]=1;
            rows[i+14]=car.tint;
            rows[i+15]=.95;
            i+=16;
            if(i===rows.length)break;
        }
        for(const t of trains){
            if(i===rows.length)break;
            const x=wrap(t.x+t.speed*seconds);
            if((x-cx)**2+(t.z-cz)**2+(rail.y-cy)**2>420**2)continue;
            rows[i]=t.id;
            rows[i+3]=460;
            rows[i+4]=x;
            rows[i+5]=rail.y;
            rows[i+6]=t.z;
            rows[i+8]=0;
            rows[i+10]=1;
            rows[i+11]=rows[i+12]=rows[i+13]=1;
            rows[i+14]=1;
            rows[i+15]=.95;
            i+=16;
        }
        engine.setCityInstances(rows.subarray(0,i));
        return i/16;
    };
}
