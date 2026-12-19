// Run against the Nightshift SDK before the lab client changes its actors.
export async function verifyNightshift({createEngine}){
    const c=document.createElement("canvas");
    c.width=960;c.height=540;
    const e=await createEngine(c);
    try{
        const gl=e.device.gl;
        const assert=(test,why)=>{if(!test)throw Error(why)};
        const frame=(dt=0)=>{e.draw(dt);assert(gl.getError()===0,"WebGL error");return e.probeStats()};
        e.quality=2;e.taa=false;e.setRenderScale(100);
        e.setWeather({rain:0,mist:0,clouds:.2,wetness:1});
        const start=frame();
        assert(start.active&&start.faces===6&&start.triangles>0,"No initial capture");
        assert(frame().faces===0,"Warm probe cache miss");
        const read=()=>{
            const img=new Uint8Array(c.width*c.height*4);
            gl.readPixels(0,0,c.width,c.height,gl.RGBA,gl.UNSIGNED_BYTE,img);
            return img;
        };
        const diff=(a,b)=>{
            let changed=0,mean=0;
            for(let i=0;i<a.length;i+=4){
                let d=0;
                for(let j=0;j<3;j++)d+=Math.abs(a[i+j]-b[i+j]);
                if(d>9)changed++;
                mean+=d;
            }
            return {changed,mean:mean/(3*c.width*c.height)};
        };
        const main=read();
        frame();const control=diff(main,read());
        e.setContactShadows(false);frame();const contact=diff(main,read());
        e.setContactShadows(true);e.setProbe(false);
        assert(!frame().active,"Disabled probe active");
        const probe=diff(main,read());
        for(const [name,value] of Object.entries({probe,contact})){
            assert(value.changed>control.changed+100,name+" rendered no visible change");
            assert(value.changed<c.width*c.height*.4,name+" affected distant surfaces");
        }
        e.setProbe(true);frame();
        const lamps=[];
        for (const i of [8,9,10]) {
            const lamp=e.actors[i];
            assert(lamp[0]===49094+i && (lamp[2]&384)===384,"Expected priority spotlight");
            lamps.push(lamp[7]);
            lamp[7]+=180;
            e.buffer().set(lamp);
            assert(e.api.set_actor(i),"Rotate lamp");
        }
        frame();const reversed=diff(main,read());
        assert(reversed.changed>control.changed+1000,"Lamp orientation did not change lighting");
        for (const i of [8,9,10]){
            const lamp=e.actors[i];
            lamp[7]=lamps[i-8];
            e.buffer().set(lamp);
            assert(e.api.set_actor(i),"Restore lamp");
        }
        frame();
        const restored=diff(main,read());
        // Screen-space sampling varies slightly on a stationary frame. Measure the excess over the control.
        assert(restored.changed-control.changed < (reversed.changed-control.changed)*.1 &&
            restored.mean-control.mean < (reversed.mean-control.mean)*.1,"Reversing the rotation did not restore the surface light");
        const car=e.actors[0];
        const move=x=>{
            car[3]=x;e.buffer().set(car);
            assert(e.api.set_actor(0),"Pose update failed");
            return frame(1/60);
        };
        const steps=[.3,.6,.9,1.2,1.5].map(x=>move(x).faces);
        assert(steps.every(n=>n>0&&n<=2),"Moving refresh exceeded face budget");
        assert(move(10).faces===6,"Teleport needed a fresh capture");
        move(0);
        const initial=e.weatherState();
        e.setWeather({rain:1,mist:.7},1.6);
        for(let i=0;i<48;i++)frame(1/60);
        const middle=e.weatherState();
        assert(Math.abs(middle.rain-.5)<.002,"Rain transition midpoint");
        e.setWeather({wetness:0,rain:0},.8);
        for(let i=0;i<50;i++)frame(1/60);
        const final=e.weatherState();
        assert(!final.rain&&!final.wetness,"Weather could not be redirected");
        e.setWeather(null);frame();
        assert(e.weatherState().rain>.8,"Weather lost the authored settings");
        return {size:[c.width,c.height],start,control,contact,probe,reversed,restored,steps,initial,middle,final};
    }finally{e.dispose()}
}
