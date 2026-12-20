// Orthographic coverage diagram. Draw the measured triangles, with a monochrome
// floor and flat shading to keep the selection legible at thumbnail sizes.
import {readFile,mkdir} from "node:fs/promises";
import {join} from "node:path";
import {spawnSync} from "node:child_process";
import assert from "node:assert/strict";
const {bounds,objects}=JSON.parse(await readFile(process.argv[2],"utf8"));
const out=process.argv[3];
await mkdir(out,{recursive:true});
const W=2880,H=1620,N=W*H,s=45,cy=H*.544;
const sn=.43,cs=Math.sqrt(1-sn*sn),slope=.54,rise=Math.sqrt(1-slope*slope);
function project([x,y,z]){
  const u=x*cs-z*sn, v=x*sn+z*cs;
  return [W/2+s*u,cy+s*(v*slope-y*rise),v*rise+y*slope];
}
function world(px,py,h=0){
  const u=(px-W/2)/s,v=((py-cy)/s+h*rise)/slope;
  return [u*cs+v*sn,h,v*cs-u*sn];
}
const zi=new Float32Array(N), material=new Uint8Array(N);
const shade=new Float32Array(N), pixels=Buffer.alloc(N*3);
function triangle(points,code){
  const [[ax,ay,az],[bx,by,bz],[cx,cy2,cz]]=points.map(project);
  const x1=bx-ax,y1=by-ay,x2=cx-ax,y2=cy2-ay;
  const det=x1*y2-x2*y1;
  if(Math.abs(det)<.001)return;
  const dx1=(bz-az)*s,dx2=(cz-az)*s,sign=Math.sign(det);
  const nx=(y1*dx2-dx1*y2)*sign,ny=(dx1*x2-x1*dx2)*sign,nz=det*sign;
  const l=Math.max(.08,(-nx*.35-ny*.8+nz*.43)/Math.hypot(nx,ny,nz));
  const top=Math.max(0,Math.floor(Math.min(ay,by,cy2)));
  const bottom=Math.min(H,Math.ceil(Math.max(ay,by,cy2)));
  const left=Math.max(0,Math.floor(Math.min(ax,bx,cx)));
  const right=Math.min(W,Math.ceil(Math.max(ax,bx,cx)));
  for(let y=top;y<bottom;y++)for(let x=left;x<right;x++){
    const u=((x+.5-ax)*y2-(y+.5-ay)*x2)/det;
    const v=(x1*(y+.5-ay)-y1*(x+.5-ax))/det;
    if(u<0||v<0||u+v>1)continue;
    const i=y*W+x,z=az+(bz-az)*u+(cz-az)*v;
    if(z>zi[i]){zi[i]=z;material[i]=code;shade[i]=l}
  }
}
function blend(i,a,b,c,k=1){
  pixels[i*3]=pixels[i*3]*(1-k)+Math.min(a,255)*k;
  pixels[i*3+1]=pixels[i*3+1]*(1-k)+Math.min(b,255)*k;
  pixels[i*3+2]=pixels[i*3+2]*(1-k)+Math.min(c,255)*k;
}
function edge(a,b,k){
  const [ax,ay]=project(a),[bx,by]=project(b);
  const steps=Math.ceil(Math.hypot(bx-ax,by-ay));
  for(let q=0;q<steps;q++){
    const x=Math.round(ax+(bx-ax)*q/steps),y=Math.round(ay+(by-ay)*q/steps);
    for(let i=-1;i<=1;i++)for(let j=-1;j<=1;j++){
      if(x+i>=0&&x+i<W&&y+j>=0&&y+j<H)blend((y+j)*W+x+i,255,218,156,k);
    }
  }
}
for(const label of ["before","after"]){
  zi.fill(-1e6);material.fill(0);shade.fill(0);pixels.fill(0);
  for(const item of objects){
    if(!item.retained&&label==="after")continue;
    const floor=item.triangles.some(t=>t.some(p=>p[0]<-19.9))&&item.triangles.some(t=>t.some(p=>p[0]>19.9));
    for(const t of item.triangles)triangle(t,floor?1:item.retained?3:2);
  }
  for(let y=0;y<H;y++)for(let x=0;x<W;x++){
    const i=y*W+x,code=material[i],l=shade[i],depth=zi[i];
    const [u,,v]=world(x,y);
    const falloff=Math.max(.05,1-Math.hypot(u,v)*.028);
    const grid=Math.min(Math.abs(u-Math.round(u)),Math.abs(v-Math.round(v)))<.034?1:0;
    const major=Math.min(Math.abs(u-5*Math.round(u/5)),Math.abs(v-5*Math.round(v/5)))<.052?1:0;
    if(code<=1){
      let ao=1;
      if(code===1){
        for(const t of [3,10,26,52,98]){
          for(const d of [t,-t,t*W,-t*W]){
            if(material[i+d]>1)ao-=.041;
          }
        }
      }
      const floor=code===1;
      const base=floor?(.86+l*.19)*ao:.24;
      const bright=base*(27+14*falloff+grid*22+major*22);
      blend(i,bright*.65,bright*1.04,bright*1.47+3);
      if(floor&&u>=bounds[0][0]&&u<=bounds[1][0]&&v>=bounds[0][2]&&v<=bounds[1][2])
        blend(i,255,118,62,.42);
    }else{
      const k=.48+l*.55;
      if(code===3)blend(i,255*k+13,137*k+6,64*k);
      else blend(i,114*k+12,164*k+13,193*k+11);
      if(Math.abs(zi[i-2]-depth)>.25||Math.abs(zi[i-2*W]-depth)>.25)
        blend(i,229,245,255,.62);
    }
  }
  for(let a=0;a<8;a++){
    const p=[0,1,2].map(j=>bounds[(a>>j)&1][j]);
    for(let j=0;j<3;j++)if(!(a&(1<<j))){
      const end=p.slice();end[j]=bounds[1][j];
      edge(p,end,(a&2)?.98:.55);
    }
  }
  const dst=join(out,"quality-02-region-"+label+".webp");
  const p=spawnSync("ffmpeg",["-v","error","-nostdin","-y","-f","rawvideo","-pix_fmt","rgb24",
    "-s",W+"x"+H,"-i","pipe:0","-filter_threads","1","-vf","scale=1920:1080:flags=lanczos",
    "-vcodec","libwebp","-quality","95","-frames:v","1",dst],{input:pixels});
  assert.equal(p.status,0,String(p.stderr));
  console.log(dst);
}
