// A small software drawing host. The only moving transforms come from Rust.
// Coordinates are metres, +Y up. The camera looks towards the far end of -Z.
const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
const add = (a, b, t = 1) => [a[0]+t*b[0], a[1]+t*b[1], a[2]+t*b[2]];
const dot = (a, b) => a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const cross = (a,b) => [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]];
function unit(v) {
    const n = Math.hypot(...v);
    return n > 1e-8 ? v.map(x => x/n) : [1,0,0];
}
function rotate(q, v) {
    const t = cross(q, v);
    return add(add(v, t, 2*q[3]), cross(q,t), 2);
}

function camera(w, top, bottom) {
    const room = bottom - top;
    const nearY = bottom - 0.036*room;
    const farY = top + room*(w < room ? 0.285 : 0.36);
    const nearScale = Math.min(room*0.66, (w-30)/2.38);
    const farScale = Math.min(room*0.281, nearScale*0.6);
    const ratio = nearScale / farScale;
    const slope = (nearY - farY)/(6*nearScale);
    const pitch = Math.atan(slope*(1+ratio)*0.5);
    const s = Math.sin(pitch), c = Math.cos(pitch);
    const depth = 6*c/(ratio-1);
    const height = slope * depth * ratio;
    const zCam = 5+(depth-height*s)/c;
    const focal = nearScale*depth;
    const cy = nearY-nearScale*(height*c-(zCam-5)*s);
    const project = ([x,y,z]) => {
        const d = (zCam-z)*c + (height-y)*s;
        const scale = focal/Math.max(0.01,d);
        return [w/2+x*scale, cy+scale*((height-y)*c-(zCam-z)*s),scale];
    };
    return {project, eye:[0,height,zCam], farY, nearY, nearScale, room, top,
        atY(y) {
            const t = (y-farY)/(nearY-farY);
            return -1+6*ratio*t/(1+t*(ratio-1));
        }
    };
}

function gradient(g, colors) {
    for (let i=0;i<colors.length;i++) {
        const item = colors[i];
        if (typeof item === "string") g.addColorStop(i/(colors.length-1),item);
        else g.addColorStop(...item);
    }
    return g;
}
function polygon(ctx, points, fill) {
    ctx.beginPath();
    for (const [x,y] of points) ctx.lineTo(x,y);
    ctx.closePath();
    ctx.fillStyle = fill;
    ctx.fill();
}
function oval(ctx,x,y,r,s,fill) {
    ctx.fillStyle=fill;
    ctx.beginPath();
    ctx.ellipse(x,y,r,s,0,0,Math.PI*2);
    ctx.fill();
}
function glow(ctx,x,y,w,h,color) {
    ctx.save();
    ctx.translate(x,y);
    ctx.scale(w,h);
    const fill=gradient(ctx.createRadialGradient(0,0,0,0,0,1),[color,color.slice(0,7)+"00"]);
    ctx.fillStyle=fill;
    ctx.fillRect(-1,-1,2,2);
    ctx.restore();
}

// Cache the fixed architecture, floor and inlays once per display size.
function drawRoom(ctx,w,h,cam) {
    const {project:P,room,top,atY,farY}=cam;
    const floor=(x,z)=>P([x,0,z]);
    const back=-2.55, front=atY(h+2);
    const [,base,scale]=floor(0,back);
    const lane=2.87;
    const lanes=Math.floor(w/(2*lane*scale))+1;
    const board=(x1,x2,z1,z2,color)=>{
        polygon(ctx,[floor(x1,z1),floor(x2,z1),floor(x2,z2),floor(x1,z2)],color);
    };
    const vert=(a,b,colors)=>gradient(ctx.createLinearGradient(0,a,0,b),colors);
    let seed=53182;
    function random() {
        seed = (Math.imul(seed,1664525)+1013904223)>>>0;
        return seed / 4294967296;
    }
    ctx.fillStyle="#081323";
    ctx.fillRect(0,0,w,h);
    ctx.fillStyle=vert(top,base,["#07101d","#243958","#0a1525","#07101c"]);
    ctx.fillRect(0,top,w,base-top);
    const pinsTop=P([0,0.6,-1.02])[1];
    const fascia=Math.max(top+24,pinsTop-0.017*room);
    const sign=(top+fascia)/2;
    const size=Math.min((fascia-top)*0.66,scale*0.52);
    for(let i=-lanes;i<=lanes;i++) {
        const x=w/2+i*lane*scale;
        const wide=lane*scale;
        ctx.fillStyle=vert(top,fascia,["#0c182b","#192e49","#13253b"]);
        ctx.fillRect(x-wide/2+1,top,wide-2,fascia-top);
        for(let k=-13;k<=13;k++){
            const l=x+k*wide/28;
            ctx.fillStyle="#02091a38";
            ctx.fillRect(l,top,1,fascia-top);
        }
        ctx.fillStyle="#030c1b";
        ctx.fillRect(x-wide/2+2,fascia,wide-4,base-fascia);
        ctx.fillStyle=vert(fascia,base,["#284362","#152841","#081428","#0a1626"]);
        ctx.fillRect(x-wide*.46,fascia,wide*.92,base-fascia);
        ctx.fillStyle="#08111f";
        ctx.fillRect(x-wide/2+1,fascia-3,wide-2,5);
        ctx.fillRect(x-wide/2-2,top,4,base-top);
        const lit=i===0;
        const hue=lit?"#ffc064":"#92aecc";
        glow(ctx,x,sign,wide*0.52,size*1.4,lit?"#ffc26524":"#7bbfff1e");
        ctx.save();
        ctx.shadowBlur=lit?12:0;
        ctx.shadowColor="#ff9f3f80";
        ctx.fillStyle=hue;
        ctx.font="900 italic "+size+"px Arial,sans-serif";
        ctx.textAlign="center";ctx.textBaseline="middle";
        ctx.fillText(String(i+5).padStart(2,"0"),x,sign+size*.035);
        for(const side of [-1,1]) {
            ctx.save();
            ctx.translate(x,sign);ctx.scale(side,1);
            // The paired arrows and light bars belong to the pinsetter.
            for(let k=0;k<2;k++){
                const a=size*(.87+.28*k), b=size*.23;
                polygon(ctx,[[a,-b],[a+.15*size,-b],[a+.01*size,0],[a+.15*size,b],
                    [a,b],[a-.14*size,0]],hue);
            }
            ctx.fillStyle=lit?"#e9ad5b":"#6286ac";
            ctx.fillRect(size*1.55,-1,Math.max(0,wide*.411-size*1.55),2);
            ctx.restore();
        }
        ctx.fillStyle=lit?"#fff1c8":"#aec7dc";
        ctx.fillRect(x-wide*.41,fascia,wide*.82,3);
        ctx.restore();
        glow(ctx,x,fascia+4,wide*.59,(base-fascia)*.97,lit?"#ffe09b4d":"#b3d2ff50");
        for (const side of [-1,1]) {
            ctx.fillStyle="#091121";
            ctx.fillRect(x+side*wide*.44-2,fascia+4,4,base-fascia-4);
        }
    }
    ctx.fillStyle="#050d18";
    ctx.fillRect(0,base,w,h-base);
    // Each plank has its own joints, fibres and reflectance.
    const planks=27, plank=2.36/planks;
    for(let i=-lanes;i<=lanes;i++){
        const mid=i*lane, main=i===0;
        const timber=main ? vert(base,h,["#c18346","#d89b58","#b87438","#9a572e"]) :
            vert(base,h,["#3a526e","#2e405b","#22324b"]);
        board(mid-1.18,mid+1.18,back,front,timber);
        for(let k=0;k<planks;k++){
            const l=mid-1.18+k*plank;
            const r=l+plank;
            const tint=random()>.5?"rgba(255,230,167,":"rgba(62,23,10,";
            board(l,r,back,front,tint+(main ? .17 : .07)*random()+")");
            board(l,l+.0024,back,front,main?"#301c173d":"#030b1f35");
            for(let z=back+random()*3.4;z<front;z+=2.5+random()*2.2){
                board(l,r,z,z+.003,main?"#47210c4a":"#0b111c3f");
                board(l,r,z,Math.min(z+1.85,front),tint+random()*.048+")");
            }
            if(main) for(let j=0;j<20;j++){
                const x=l+random()*plank, z=back+random()*(front-back);
                const len=Math.min(.12+random()*1.7,front-z);
                polygon(ctx,[floor(x,z),floor(x+.002+random()*.005,z+len*.5),floor(x+.002,z+len)],
                    random()>.5?"#fff4bf25":"#602d161b");
            }
        }
        for(const side of [-1,1]){
            const strip=(a,b,color)=>board(mid+side*a,mid+side*b,back,front,color);
            strip(1.18,1.205,main?"#fac77e":"#5f738e");
            strip(1.205,1.24,"#1b2435");
            strip(1.24,1.37,"#060f21");
            strip(1.30,1.36,"#101f33");
            strip(1.36,1.435,"#273c54");
            strip(1.368,1.397,main?"#ffb74d":"#597891");
            strip(1.374,1.385,main?"#ffebae":"#7d92ac");
        }
    }
    // Light spill on the lane, darkest near the ball return.
    glow(ctx,w*.5,farY,scale*1.9,room*.38,"#ffdf9a43");
    glow(ctx,w*.5,farY+room*.19,scale*.86,room*.68,"#fff1cf4a");
    for(const side of [-1,1]) {
        const far=floor(side*1.382,back),near=floor(side*1.382,front);
        ctx.save();
        ctx.shadowBlur=20;
        ctx.shadowColor="#ffad39";
        ctx.strokeStyle="#ffe695";
        ctx.lineWidth=1.6;
        ctx.beginPath();ctx.moveTo(far[0],far[1]);ctx.lineTo(near[0],near[1]);ctx.stroke();
        ctx.restore();
        const t=side*0.87;
        board(t-side*.06,t+side*.06,back,front,vert(base,h,["#fff7dd00","#fff2b91f","#fff0aa00"]));
    }
    // Regulation-inspired sight marks.
    for(let i=-3;i<=3;i++) {
        const x=i*.269, z=2.2+Math.abs(i)*.19;
        polygon(ctx,[floor(x,z-.16),floor(x+.043,z+.09),floor(x,z+.045),floor(x-.043,z+.09)],"#4e2d23bd");
    }
    for(let i=-4;i<=4;i++) {
        const [x,y,s]=floor(i*.23,4.2);
        oval(ctx,x,y,s*.012,s*.007,"#573123c9");
    }
    board(-1.18,1.18,5.32,5.34,"#202a3b");
    const wash=gradient(ctx.createLinearGradient(0,0,w,0),[
        [0,"#020914a8"],[.28,"#02091415"],[.45,"#02091400"],[.55,"#02091400"],[.72,"#02091415"],[1,"#020914a8"]]);
    ctx.fillStyle=wash;ctx.fillRect(0,top,w,h-top);
    ctx.fillStyle=vert(top,top+room*.07,["#030a1788","#030a1700"]);
    ctx.fillRect(0,top,w,room*.07);
}

// A turned pin. Each row is a height and radius in metres. The orientation
// is the quaternion of the matching Rust box, including its out-of-plane tilt.
const profile=[
    [-.3,.063],[-.287,.073],[-.24,.088],[-.185,.099],[-.142,.1],[-.096,.092],
    [-.047,.078],[.018,.055],[.056,.047],[.078,.045],[.1,.045],[.121,.046],
    [.144,.051],[.174,.062],[.202,.071],[.228,.073],[.251,.069],[.272,.059],
    [.286,.045],[.296,.026],[.3,.003]
];
const pinWhite=["#8a745d","#e5d6b8","#fffbea","#fffef8","#f4f9ff","#d5e0ec","#91a1b9","#7b899e","#cecabe"];
const pinRed=["#811c0f","#ff4a26","#ff6344","#f64428","#d8261d","#a71c18","#691315","#c2341a"];
function drawPin(ctx,cam,body,reflection=false) {
    const {p,q}=body;
    const axis=rotate(q,[0,1,0]);
    const eye=unit(add(reflection?[0,-cam.eye[1],cam.eye[2]]:cam.eye,p,-1));
    const side=unit(cross(axis,eye)), face=cross(side,axis);
    const view=dot(axis,eye);
    const P=reflection ? v=>cam.project([v[0],-v[1],v[2]]) : cam.project;
    // Project the front and back arcs of each lathe ring. Sorting bands by
    // depth keeps end caps visible when a pin rolls towards the camera.
    const rings=profile.map(([height,r])=>{
        const c=add(p,axis,height);
        const a=P(add(c,side,-r)), b=P(add(c,side,r));
        const arc=(t)=>{
            const m=P(add(c,face,t*r));
            return [4/3*(m[0]-(a[0]+b[0])*.5),4/3*(m[1]-(a[1]+b[1])*.5)];
        };
        return {height,a,b,front:arc(1),back:arc(-1)};
    });
    if(view<0) rings.reverse();
    function arc(path,a,b,[dx,dy]) {
        path.bezierCurveTo(a[0]+dx,a[1]+dy,b[0]+dx,b[1]+dy,b[0],b[1]);
    }
    const surface=new Path2D(), stripes=new Path2D();
    for(let i=1;i<rings.length;i++) {
        const low=rings[i-1],hi=rings[i];
        const h=Math.min(low.height,hi.height);
        surface.moveTo(low.a[0],low.a[1]);
        arc(surface,low.a,low.b,low.front);
        surface.lineTo(hi.b[0],hi.b[1]);
        arc(surface,hi.b,hi.a,hi.back);
        surface.closePath();
        if(h===.056 || h===.1) {
            stripes.moveTo(low.a[0],low.a[1]);
            arc(stripes,low.a,low.b,low.front);
            stripes.lineTo(hi.b[0],hi.b[1]);
            arc(stripes,hi.b,hi.a,hi.front);
            stripes.closePath();
        }
    }
    const shade=(radius,colors)=>{
        const [ax,ay]=P(add(p,side,-radius)),[bx,by]=P(add(p,side,radius));
        return gradient(ctx.createLinearGradient(ax,ay,bx,by),colors);
    };
    ctx.fillStyle=reflection?"#fff1c8":shade(.101,pinWhite);
    ctx.fill(surface);
    if(reflection) return;
    ctx.save();
    ctx.clip(surface);
    ctx.fillStyle=shade(.052,pinRed);
    if(view>-.81 && view<.975) ctx.fill(stripes);
    const [bx,by,bs]=P(add(p,axis,-.28));
    glow(ctx,bx,by,bs*.14,bs*.075,"#52412d43");
    const [hx,hy,hs]=P(add(p,axis,.224));
    glow(ctx,hx-hs*.02,hy-hs*.026,hs*.045,hs*.043,"#ffffffda");
    ctx.restore();
    if(view<-.07) {
        const cap=rings[rings.length-1];
        ctx.fillStyle=shade(.065,["#776452","#bfa993","#dcd4c9"]);ctx.beginPath();
        ctx.moveTo(cap.a[0],cap.a[1]);
        arc(ctx,cap.a,cap.b,cap.front);
        arc(ctx,cap.b,cap.a,cap.back);
        ctx.fill();
    }
}

function drawBall(ctx,cam,body) {
    const {p,q}=body;
    const [x,y,s]=cam.project(p), r=s*.16;
    ctx.save();ctx.translate(x,y);ctx.scale(r,r);
    const fill=gradient(ctx.createRadialGradient(-.36,-.44,.05,-.18,-.21,1.27),[
        [0,"#fff192"],[.33,"#ffc044"],[.62,"#f28213"],[.83,"#a53809"],[.94,"#71220b"],[1,"#da7321"]]);
    oval(ctx,0,0,1,1,fill);
    ctx.clip();
    const eye=unit(add(cam.eye,p,-1));
    const right=unit(cross([0,1,0],eye)), up=unit(cross(eye,right));
    const point=v=>[dot(v,right),-dot(v,up)];
    // Thin gold swirls roll with the sphere instead of sliding across its face.
    for(let j=0;j<11;j++) {
        ctx.beginPath();
        let start=true;
        for(let i=0;i<=65;i++){
            const t=i*.098;
            const a=(j-5)*.212 + .11*Math.sin(3*t+j*.53);
            const x=Math.cos(a)*Math.sin(t),y=Math.sin(a);
            const v=rotate(q,[.866*x+.5*y,.866*y-.5*x,Math.cos(a)*Math.cos(t)]);
            if(dot(eye,v)<0){start=true;continue;}
            if(start) ctx.moveTo(...point(v)); else ctx.lineTo(...point(v));
            start=false;
        }
        ctx.lineWidth=j%3===0 ? .054 : .014;ctx.strokeStyle=j%2?"#fff4ba3d":"#a6431129";ctx.stroke();
    }
    for(const raw of [[-.27,.62,.75],[.08,.72,.69],[.03,.37,.93]]) {
        const n=rotate(q,unit(raw)), facing=dot(eye,n);
        if(facing<=0)continue;
        const [u,v]=point(n);
        ctx.save();ctx.translate(u,v);ctx.rotate(Math.atan2(v,u));
        oval(ctx,.005,.014,.129*facing,.13,"#ffde87");
        oval(ctx,0,0,.117*facing,.117,"#602306");
        oval(ctx,-.007*facing,-.021,.096*facing,.092,"#130e1a");
        ctx.restore();
    }
    glow(ctx,-.48,-.56,.25,.16,"#ffffffb5");
    oval(ctx,-.48,-.58,.09,.034,"#fffdebdd");
    ctx.restore();
}

class Alley {
    constructor(canvas) {
        this.canvas=canvas;
        this.ctx=canvas.getContext("2d",{alpha:false});
        this.room=document.createElement("canvas");
    }
    resize() {
        const {width:w, height:h}=this.canvas.getBoundingClientRect();
        const top=document.querySelector("header").getBoundingClientRect().bottom;
        const bottom=Math.max(top+130,document.getElementById("deck").getBoundingClientRect().top);
        this.w=w;this.h=h;
        this.ratio=Math.min(2,window.devicePixelRatio || 1);
        this.cam=camera(w,top,bottom);
        this.canvas.width=Math.round(w*this.ratio);
        this.canvas.height=Math.round(h*this.ratio);
        const density=Math.max(this.ratio,Math.min(1.6,Math.sqrt(4e6/(w*h))));
        this.room.width=Math.round(w*density);
        this.room.height=Math.round(h*density);
        const bg=this.room.getContext("2d",{alpha:false});
        bg.setTransform(density,0,0,density,0,0);
        drawRoom(bg,w,h,this.cam);
    }
    aimAt(clientX) {
        const scale=this.cam.project([0,.16,5])[2];
        return Math.round((clientX-this.w/2)*1000/scale);
    }
    draw(bodies,aim,seconds) {
        const {w,h,ctx,cam,ratio}=this;
        const {project:P,farY,room}=cam;
        const t=matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : clamp(seconds/.95,0,1);
        const ease=t*t*(3-2*t);
        const zoom=1 + (w<room ? .34 : .59)*ease;
        ctx.setTransform(ratio,0,0,ratio,0,0);
        ctx.fillStyle="#081323"; ctx.fillRect(0,0,w,h);
        ctx.translate(w/2,farY+(farY-cam.top)*(zoom-1));
        ctx.scale(zoom,zoom); ctx.translate(-w/2,-farY);
        ctx.drawImage(this.room,0,0,w,h);
        const visible=bodies.filter(b=>b.p[2]>-2.56 && b.p[2]<6.4 && Math.abs(b.p[0])<8)
            .sort((a,b)=>a.p[2]-b.p[2]);
        for (const b of visible) {
            b.alpha=clamp((b.p[2]+2.56)*2,0,1);
            const [x,y,s]=P([b.p[0],0,b.p[2]]);
            if(b.id) {
                ctx.globalAlpha=b.alpha*.115;
                drawPin(ctx,cam,b,true);
            }
            const axis=b.id ? rotate(b.q,[0,1,0]) : [0,1,0];
            const [dx,dy]=P([b.p[0]+axis[0]*.23,0,b.p[2]+axis[2]*.23]);
            const extent=b.id ? Math.hypot(dx-x,dy-y) : 0;
            const radius=s*(b.id ? .13 : .245);
            const clearance=b.p[1]-(b.id ? .09+.21*Math.abs(axis[1]) : .16);
            ctx.globalAlpha=b.alpha*clamp(1-clearance*2,.15,1);
            ctx.save();
            ctx.translate(x,y);
            ctx.rotate(Math.atan2(dy-y,dx-x));
            glow(ctx,s*.026,radius*.09,radius*1.6+extent,radius*.7,"#271007ac");
            glow(ctx,0,0,radius*.95+extent,radius*.37,"#1d0d06b7");
            ctx.restore();
        }
        ctx.globalAlpha=1;
        if(aim) {
            const x=bodies[0].p[0];
            for(let i=0;i<15;i++){
                const [sx,sy,s]=P([x,.012,4.52-i*.275]);
                const d=s*.012;
                oval(ctx,sx,sy,d,d,"#fff8dfd9");
            }
            const [sx,sy,s]=P([x,.16,5]);
            const r=s*.16;
            for (const side of [-1,1]) {
                if(side*x>.92)continue;
                ctx.save();ctx.translate(sx+side*(r+Math.max(14,r*.39)),sy);
                ctx.scale(side,1);ctx.beginPath();
                ctx.moveTo(-2,-6);ctx.lineTo(4,0);ctx.lineTo(-2,6);
                ctx.lineCap="round";ctx.lineJoin="round";ctx.lineWidth=2.8;
                ctx.shadowColor="#442003";ctx.shadowBlur=6;
                ctx.strokeStyle="#fff6de";ctx.stroke();ctx.restore();
            }
        }
        for (const b of visible) {
            ctx.globalAlpha=b.alpha;
            if (b.id) drawPin(ctx,cam,b); else drawBall(ctx,cam,b);
        }
        ctx.globalAlpha=1;
    }
}
