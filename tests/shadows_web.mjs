// Hardware WebGL regression. Replaces the scene with a sunlit floor and
// checks both the cached and the moving shadow pass against a ray calculation.
export async function verifyShadowTiles({createEngine}){
    const c=document.createElement("canvas");
    c.width=960;c.height=640;
    const e=await createEngine(c);
    try{
        const gl=e.device.gl;
        const assert=(test,why)=>{if(!test)throw Error(why)};
        e.taa=false;e.quality=2;e.debug=6;
        e.camera=[0,8,1.5,0,-Math.atan2(8,1.5),58];
        for(const [key,value] of [[2,90],[3,49],[4,6],[7,0],[11,0],[38,0]]){
            e.settings[key]=value;
        }
        e.updateSettings();
        e.actors=[];
        function box(x,y,z,w,h,d,moving=false){
            const a=e.createActor(0,[x,y,z]);
            a.splice(9,3,w,h,d);
            a[19]=0;
            a[23]=moving?2:0;
            a[25]=0;
            e.addActor(a);
            return a;
        }
        box(0,-.1,0,22,.2,16);
        const block=box(-1.05,2,0,1.04,.65,.86,true);
        const bar=box(0,1.95,2.4,.15,.25,1.2);
        e.updateActors();
        const update=(idx,a)=>{
            e.buffer().set(a);
            assert(e.api.set_actor(idx)===1,"Actor edit failed");
        };
        function draw(n=1){
            let t;
            for(let j=0;j<n;j++){
                e.draw(0);
                t=e.lightingStats().shadowPages;
                assert(t.drawn<=[1,2,3,4][e.quality]&&t.resident<=64,"Page limit exceeded");
                assert(!gl.isEnabled(gl.SCISSOR_TEST)&&!gl.getError(),"Invalid GL state");
            }
            return t;
        }
        const test=(label)=>{
            const s=draw();
            assert(s.drawn===0&&s.hits===s.requested&&s.requested>0,label+" invalidated fixed geometry");
            return s;
        };
        function pixels(){
            const out=new Uint8Array(c.width*c.height*4);
            gl.readPixels(0,0,c.width,c.height,gl.RGBA,gl.UNSIGNED_BYTE,out);
            return out;
        }
        const shadowAt=x=>{
            // At z=0 projected depth is sqrt(8^2 + 1.5^2). Follow a ray
            // from the box centre away from the sun to intersect the floor.
            const point=x-2/Math.tan(49*Math.PI/180);
            const px=Math.round(480+320*point/(Math.hypot(8,1.5)*Math.tan(29*Math.PI/180)));
            const block=new Uint8Array(4*11*11);
            gl.readPixels(px-5,315,11,11,gl.RGBA,gl.UNSIGNED_BYTE,block);
            let sum=0;
            for(let i=0;i<block.length;i+=4)sum+=block[i];
            return Math.round(sum/121);
        };
        const cold=draw();
        assert(cold.drawn===3&&cold.hits===0,"Cold budget");
        draw(24);
        const warm=test("Warm view");
        const from=block[3], to=2.05;
        const before=[shadowAt(from),shadowAt(to)];
        for(let i=1;i<=21;i++){
            block[3]=from+(to-from)*i/21;
            update(1,block);test("Moving body");
        }
        const after=[shadowAt(from),shadowAt(to)];
        assert(before[1]>before[0]+100&&after[0]>after[1]+100,
            "Shadow failed to follow moving body "+JSON.stringify({before,after}));
        bar[12]=.42;update(2,bar);test("Recolour");
        e.settings[12]=.07;e.updateSettings();test("Exposure");
        e.settings[12]=0;e.updateSettings();
        const initial=pixels();
        bar[3]+=1.6;update(2,bar);
        const edited=draw();
        assert(edited.hits===0&&edited.drawn===3,"Static edit left stale tiles");
        draw(24);test("Relit");
        const settled=pixels();
        assert(settled.some((v,i)=>Math.abs(v-initial[i])>50),"Fixed caster shadow unchanged");
        e.camera[0]=100;draw(28);
        e.camera[0]=0;draw(28);
        test("Returned");
        assert(pixels().every((v,i)=>v===settled[i]),"Teleport changed the final image");
        const quality=[];
        for(e.quality of [0,1,2,3]){
            const first=draw();
            assert(first.hits===0,"Old atlas reused after quality change");
            draw(38);
            quality.push(test("Quality "+e.quality));
        }
        return {cold,warm,before,after,edited,quality};
    }finally{e.dispose()}
}
