// Invoke in a disposable capture page via page.evaluate(panelDiagnostic, {quality:3}).
// Replaces the active scene with known geometry. All measurements use HDR light,
// excluding fog, AO, temporal filtering, bloom, exposure and display transfer.
export function panelDiagnostic({quality=3,pictures=false,trace=false}={}) {
    const e=window.film.e, gl=e.device.gl;
    const rect=512, noShadow=4, width=960,height=540, distance=8, fov=50;
    const result={device:e.device.name,quality,highlight:{},edges:{},stats:{},issues:[],images:{}};
    const expect=(ok,reason)=>{if(!ok)result.issues.push(reason)};
    e.canvas.width=width; e.canvas.height=height; e.resolution=1;
    e.quality=quality; e.camera=[0,100,distance,0,0,fov]; e.debug=0; e.taa=false;
    e.setRenderScale?.(100);
    e.setRadiance?.(false);
    e.setProbe?.(false);
    e.setContactShadows?.(false);
    e.setIllumination?.(null);
    for(const i of [4,6,7,11,15,17,18,19,35,36,37,38,39])e.settings[i]=0;
    e.updateSettings();
    e.actors=[];
    function add(kind,pos,size,flags){
        const row=e.createActor(kind,pos);
        row[2]=flags; row.splice(9,3,...size);
        row.splice(12,7,.82,.82,.82,.85,0,0,-1);
        e.addActor(row);
        return row;
    }
    const wall=add(0,[0,100,-.05],[24,14,.1],noShadow);
    const lamp=add(15,[0,100,4],[3.6,.24,1],rect|noShadow);
    lamp[27]=14;
    lamp[17]=24;
    wall[15]=.18;wall[16]=.95;
    function frame(label,enabled=true,shadows=true){
        e.updateActors();e.setRectLights(enabled,shadows); e.reset=true;
        e.draw(0);
        const first=e.lightingStats().panels;
        e.draw(0);
        const stable=e.lightingStats().panels;
        const atlas=e.device.targets[43];
        const expected=(lamp[17]>0&&enabled?1:0);
        const casting=expected&&shadows&&!(lamp[2]&noShadow)?1:0;
        expect(stable.lights===expected&&stable.resident===casting&&stable.refreshed===0,label+' resident or refresh');
        expect(atlas?.format===6 && atlas.width===(casting?4*stable.tileSize:1),label+' atlas shape');
        result.stats[label]={first,stable};
        const t=e.device.targets[11], last=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
        if(!e.device.hdr||t.width!==width||t.height!==height)throw Error('Expected unscaled HDR target');
        const rgb=new Float32Array(4*width*height);
        try{
            gl.bindFramebuffer(gl.READ_FRAMEBUFFER,t.fbo);
            gl.readPixels(0,0,width,height,gl.RGBA,gl.FLOAT,rgb);
            if(gl.isContextLost()||gl.getError()!==gl.NO_ERROR)throw Error('Failed to read lighting buffer');
        }finally{gl.bindFramebuffer(gl.READ_FRAMEBUFFER,last)}
        if(pictures)result.images[label]=e.canvas.toDataURL('image/png').split(',')[1];
        const values=new Float32Array(width*height);
        for(let i=0;i<values.length;i++){
            values[i]=(rgb[4*i]+rgb[4*i+1]+rgb[4*i+2])/3;
            if(!Number.isFinite(values[i]))throw Error('Invalid radiance');
        }
        return values;
    }
    function highlight(label,base,enabled=true){
        const light=frame(label,enabled);
        let peak=0;
        for(let i=0;i<light.length;i++)peak=Math.max(peak,light[i]-base[i]);
        const center=(height/2)*width+width/2;
        const count=(span,stride)=>{
            let size=0;
            for(let j=-span/2;j<span/2;j++){
                const k=center+j*stride;
                if(light[k]-base[k]>peak*.5)size++;
            }
            return size;
        };
        return result.highlight[label]={peak,x:count(width,1),y:count(height,width)};
    }
    lamp[17]=0;
    const dark=frame('dark');
    lamp[17]=24;
    const wide=highlight('wide',dark);
    lamp[7]=180;
    const reversed=highlight('reversed',dark);
    lamp[7]=0;lamp[8]=90;
    const rolled=highlight('rolled',dark);
    lamp[8]=0;lamp[9]=.24;lamp[10]=3.6;
    const tall=highlight('tall',dark);
    const fallback=highlight('fallback',dark,false);
    expect(wide.peak>.01&&reversed.peak<wide.peak*.001,'one-sided emission');
    expect(wide.x>3*wide.y&&tall.y>3*tall.x,'width and height ignored');
    expect(Math.abs(rolled.x-tall.x)<=2&&Math.abs(rolled.y-tall.y)<=2,'panel roll did not follow transform');
    expect(fallback.peak>.01&&Math.abs(fallback.x-fallback.y)<=3,'spotlight fallback not round');

    // Off-axis lamp casts to the right of a thin vertical blocker. Normalize
    // shadowed light by the identical unshadowed frame to cancel the distance
    // falloff and material terms. Average 80 scanlines to suppress PCSS jitter.
    wall[15]=.9;wall[16]=0;
    lamp[3]=-3;lamp[2]=rect;lamp[10]=.2;lamp[17]=80;
    const card=add(0,[0,100,.65],[.65,5,.04],0);
    const px=height/(2*distance*Math.tan(fov*Math.PI/360));
    function edge(label,gap,size){
        card[5]=gap;lamp[9]=size;
        const open=frame(label+'-open',true,false);
        const shadow=frame(label);
        const curve=[];
        const a=Math.round(width/2+px*3*gap/(4-gap));
        const b=Math.round(width/2+px*(3*gap/(4-gap)+1.4));
        for(let x=a;x<b;++x){
            let ratio=0;
            for(let y=height/2-40;y<height/2+40;++y){
                const k=y*width+x;
                ratio+=shadow[k]/Math.max(1e-8,open[k]);
            }
            curve.push(ratio/80);
        }
        const crossing=q=>{
            for(let x=1;x<curve.length;x++)if(curve[x-1]<q&&curve[x]>=q)
                return a+x-1+(q-curve[x-1])/(curve[x]-curve[x-1]);
            return -1;
        };
        const left=crossing(.1),right=crossing(.9);
        const center=crossing(.5),prediction=width/2+px*(3*gap+.325*4)/(4-gap);
        expect(left>=0&&right>left&&Math.abs(center-prediction)<10,label+' missing projected shadow edge');
        return result.edges[label]={width:right-left,left,center,right,prediction,
            ...(trace?{curve:curve.map(x=>+x.toFixed(3))}:{})};
    }
    const near=edge('near',.65,.9), far=edge('far',1.65,.9), small=edge('small',1.65,.12);
    expect(far.width>near.width*1.5,'gap did not widen shadow');
    expect(far.width>small.width*1.5,'source width did not widen shadow');
    // Test actual cache invalidation independently of the unshadowed baselines.
    // The test light stays resident. Only the caster and then the eye move.
    function cache(label,lights,resident,updates){
        e.updateActors();e.draw(0);
        const first=e.lightingStats().panels;
        e.draw(0);
        const stable=e.lightingStats().panels;
        expect(first.lights===lights&&first.resident===resident&&first.refreshed===updates,
            label+' invalidation or tile budget');
        expect(!stable.refreshed&&stable.resident===resident,label+' cache did not settle');
        expect(gl.getError()===gl.NO_ERROR&&!gl.isContextLost(),label+' GL error');
        result.stats[label]={first,stable};
    }
    card[5]=.65;
    cache('caster moved',1,1,1);
    e.camera[0]=.25;
    cache('eye moved',1,1,0);
    card[2]=noShadow;
    cache('caster disabled',1,1,1);
    // Capacity is lower than the light budget. Add 16 less influential
    // emitters, then promote the weakest one. Exactly one tile should change.
    const extra=[];
    for(let i=0;i<16;++i){
        const light=add(15,[i*.1,100,4],[1,.5,1],rect);
        light[27]=14;
        light[17]=17-i;
        extra.push(light);
    }
    cache('overflow',17,16,15);
    extra[15][17]=25;
    cache('promoted',17,16,1);
    return result;
}
