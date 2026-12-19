// Reprojection, disocclusion and camera cut checks for an upscale-enabled SDK.
export async function verifyReconstruction({createEngine}){
    const c=document.createElement("canvas");
    c.width=960;c.height=540;
    const e=await createEngine(c);
    try{
        const gl=e.device.gl;
        const assert=(test,why)=>{if(!test)throw Error(why)};
        e.quality=2;e.actors=[];
        e.camera=[0,0,8,0,0,60];
        for(const [key,value] of [[4,0],[6,1],[7,0],[11,0],[12,0],[15,0],[16,0],[17,0],[18,0],[19,0],[37,0],[38,0]]){
            e.settings[key]=value;
        }
        e.updateSettings();
        const wall=e.createActor(0,[0,0,-2]);
        wall.splice(9,6,30,20,.25,.23,.54,.88);wall[19]=0;
        e.addActor(wall);
        const actor=e.createActor(0,[-2,0,0]);
        actor.splice(9,6,1.3,1.4,.51,1,.05,.05);
        actor[0]=59999;actor[19]=0;actor[23]=2;actor[25]=0;
        e.addActor(actor);e.updateActors();
        const draw=(n=1)=>{
            for(let i=0;i<n;++i)e.draw(1/60);
            assert(gl.getError()===gl.NO_ERROR,"Bad GL frame");
            return e.lightingStats();
        };
        const position=x=>{
            actor[3]=x;
            e.buffer().set(actor);
            assert(e.api.set_actor(1),"Failed to update actor");
        };
        const patch=x=>{
            const b=new Uint8Array(30*30*4);
            gl.readPixels(x-15,255,30,30,gl.RGBA,gl.UNSIGNED_BYTE,b);
            const rgb=[0,0,0];
            for(let i=0;i<b.length;i+=4)for(let k=0;k<3;k++)rgb[k]+=b[i+k];
            return rgb.map(v=>Math.round(v/900));
        };
        function identity(x,y){
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,e.device.targets[6].fbo);
            gl.readBuffer(gl.COLOR_ATTACHMENT2);
            const b=new Uint8Array(4);
            gl.readPixels(x,y,1,1,gl.RGBA,gl.UNSIGNED_BYTE,b);
            gl.readBuffer(gl.COLOR_ATTACHMENT0);gl.bindFramebuffer(gl.READ_FRAMEBUFFER,null);
            return [b[0]+256*b[1],b[3]];
        }
        const output=[];
        for(const scale of [100,75,60,50,100]){
            position(-2);e.setRenderScale(scale);
            const first=draw();
            assert(!first.motion.history,"Scale change must drop old history");
            const ready=draw(15);
            assert(ready.motion.history,"History should be active");
            const {width:w,height:h,outputWidth:ow,outputHeight:oh}=ready;
            assert(Math.abs(w-9.6*scale)<=1&&Math.abs(h-5.4*scale)<=1,"Wrong internal size");
            assert(ow===960&&oh===540,"Wrong output size");
            assert(e.device.targets[17].width===ow&&e.device.targets[18].height===oh,"History not at output size");
            const red=patch(360),blue=patch(600);
            assert(red[0]>red[2]+70&&blue[2]>blue[0]+40,"Unexpected reference colours");
            position(2);
            const moved=draw();
            const next=patch(360),now=patch(600);
            const [id,tag]=identity(Math.floor(.625*w),h/2);
            assert(id===59999&&tag===3,"Identity or reprojection key changed "+id+" / "+tag);
            assert(moved.motion.moving===1&&moved.motion.history,"Motion invalidated history");
            const diff=(a,b)=>Math.max(...a.map((v,i)=>Math.abs(v-b[i])));
            const error=Math.max(diff(next,blue),diff(now,red));
            assert(error<=4,"Old colour remained after disocclusion "+error);
            e.camera[0]=9;
            const cut=draw();
            assert(cut.motion.cut&&!cut.motion.history,"Camera teleport should reset history");
            e.camera[0]=0;
            assert(!draw().motion.history,"Return should reset history");
            assert(draw().motion.history,"Camera never settled");
            e.taa=false;assert(!draw().motion.history,"Spatial-only mode did not stop temporal accumulation");
            e.taa=true;assert(!draw().motion.history,"Resolved an invalid spatial history");
            output.push({scale,input:[w,h],display:[ow,oh],red,blue,now,next,error,tag,id});
        }
        for(const s of [-1,0,49,100.1,101,NaN]){
            let threw=false;
            try{e.setRenderScale(s)}catch(error){threw=error instanceof RangeError}
            assert(threw,"Invalid scale accepted");
        }
        return output;
    }finally{e.dispose()}
}
