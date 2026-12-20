import assert from "node:assert/strict";

// Display-referred 8-bit RGB. Ignore alpha, which can carry auxiliary depth.
// Temporal error is the change in signed residual at the same screen pixel.
export function comparePixels(reference,candidate,width,prior=null,visuals=false) {
    if(reference.length!==candidate.length||reference.length%(width*4)!==0||
        prior&&(prior.reference.length!==reference.length||prior.candidate.length!==reference.length)){
        throw Error("Inconsistent frame dimensions");
    }
    const size=reference.length/4;
    const map=visuals?Buffer.alloc(size*4):null;
    let sum=0,changedPixels=0,over12=0,peak=0,worst=null;
    for(let i=0;i<reference.length;i+=4){
        let max=0;
        for(let c=i;c<i+3;c++){
            const diff=Math.abs(candidate[c]-reference[c]-(prior?prior.candidate[c]-prior.reference[c]:0));
            sum+=diff;
            if(diff>max)max=diff;
        }
        if(max>0)changedPixels++;
        if(max>12)over12++;
        if(max>peak){peak=max;worst=[(i/4)%width,Math.floor(i/(4*width))];}
        if(map){
            // Distinguish a small change from a conspicuous error. Every
            // nonzero pixel is visible on the dark background.
            map[i]=max>12?255:Math.min(130,6+max*9);
            map[i+1]=max>12?Math.max(20,224-max):max?88+max*10:12;
            map[i+2]=max>12?42:max?222:24;
            map[i+3]=255;
        }
    }
    return {map,metrics:{mean:+(sum/(3*size)).toFixed(7),peak,worst,changedPixels,over12,
        percentOver12:+(100*over12/size).toFixed(6)}};
}

function rowsOf(edge,width,height){
    const rows=Array.from({length:height},()=>[]);
    for(const n of edge){
        if(!Number.isInteger(n)||n<0||n>=width*height)throw Error("Invalid silhouette index");
        rows[Math.floor(n/width)].push(n%width);
    }
    return rows;
}

// Exact nearest Euclidean distance. Search adjoining rows until no closer
// point is possible. Rows are sorted by the full-screen readback.
function closest(n,rows,width){
    const x=n%width,y=Math.floor(n/width);
    let best=Infinity;
    function inspect(row,dy){
        if(!row?.length)return;
        let lo=0,hi=row.length;
        while(lo<hi){
            const m=(lo+hi)>>1;
            if(row[m]<x)lo=m+1;
            else hi=m;
        }
        const dx=Math.min(lo<row.length?row[lo]-x:Infinity,lo?x-row[lo-1]:Infinity);
        best=Math.min(best,dx*dx+dy*dy);
    }
    inspect(rows[y],0);
    for(let d=1;d*d<best&&d<rows.length;d++){
        inspect(rows[y+d],d);inspect(rows[y-d],d);
    }
    return Math.sqrt(best);
}

export function compareEdges(reference,candidate,width,height,visuals=false){
    if(!reference.length||!candidate.length)throw Error("Missing depth silhouette");
    const a=rowsOf(reference,width,height),b=rowsOf(candidate,width,height);
    const mask=new Uint8Array(width*height);
    for(const n of reference)mask[n]|=1;
    for(const n of candidate)mask[n]|=2;
    const map=visuals?Buffer.alloc(width*height*4):null;
    let over1=0,sum=0;
    const distances=[];
    for(let n=0;n<mask.length;n++){
        const side=mask[n];
        if(map){
            map[4*n]=side===1?255:side===3?94:6;
            map[4*n+1]=side===2?203:side===3?106:12;
            map[4*n+2]=side===2?245:side===3?128:24;
            map[4*n+3]=255;
        }
        if(side===0||side===3)continue;
        const d=closest(n,side===1?b:a,width);
        distances.push(d);sum+=d;if(d>1)over1++;
    }
    distances.sort((x,y)=>x-y);
    const count=reference.length+candidate.length;
    return {map,metrics:{reference:reference.length,candidate:candidate.length,unmatched:distances.length,
        over1,mean:+(sum/count).toFixed(7),
        p95:+(distances[distances.length-1-Math.floor(count*.05)]||0).toFixed(4),
        max:+(distances.at(-1)||0).toFixed(4)}};
}

export function pageDelta(a,b){
    const prior=new Set(a),now=new Set(b);
    const added=b.filter(x=>!prior.has(x));
    const removed=a.filter(x=>!now.has(x));
    return {added,removed};
}

// An outgoing page and an incoming descendant must belong to one placement.
export function levelEvents(moving,catalogs){
    const events=[];
    for(const [index,row] of moving.entries()){
        const {added,removed}=row.pages;
        const prior=new Set(removed),next=new Set(added);
        const groups=new Map();
        function pair(id,other,direction){
            const [slot,object,page]=id.split("/").map(Number);
            const {parent}=catalogs.get(slot);
            assert.ok(page>=0&&page<parent.length);
            for(let child=page;child!==0;child=parent[child]){
                const key=[slot,object,parent[child]].join("/");
                if(!other.has(key))continue;
                if(!groups.has(key))groups.set(key,{step:index+1,slot,object,direction,
                    parent:parent[child],descendants:[],peakResidualChange:row.temporal.peak});
                groups.get(key).descendants.push(page);
                break;
            }
        }
        for(const id of added)pair(id,prior,"refine");
        for(const id of removed)pair(id,next,"coarsen");
        events.push(...groups.values());
    }
    return events;
}
