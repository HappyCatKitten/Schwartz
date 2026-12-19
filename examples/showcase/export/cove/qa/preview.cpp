#include <algorithm>
#include <cmath>
#include <cstdint>
#include <vector>
#include <array>
using std::max;using std::min;
struct V{
 float x,y,z;
 V operator+(V b)const{return {x+b.x,y+b.y,z+b.z};}
 V operator-(V b)const{return {x-b.x,y-b.y,z-b.z};}
 V operator*(float t)const{return {x*t,y*t,z*t};}
};
V cross(V a,V b){return {a.y*b.z-a.z*b.y,a.z*b.x-a.x*b.z,a.x*b.y-a.y*b.x};}
float dot(V a,V b){return a.x*b.x+a.y*b.y+a.z*b.z;}
V norm(V a){return a*(1.f/sqrtf(max(1.e-14f,dot(a,a))));}
struct Vertex{V p,c;};
static int w,h;static float f;static V eye,aim,rightv,up;static std::vector<V>color;static std::vector<float>depth;
V project(V p){V r=p-eye;float z=dot(r,aim);return {w*.5f+dot(r,rightv)*f/z,h*.5f-dot(r,up)*f/z,z};}
float shade(V n){return .67f+.44f*std::clamp(dot(n,{-.064f,.85f,.523f}),-.46f,1.f);}
void tri(Vertex a,Vertex b,Vertex c){
 auto A=a.p,B=b.p,C=c.p;
 if(min(A.z,min(B.z,C.z))<.2f)return;
 int x0=max(0,(int)floorf(min(A.x,min(B.x,C.x)))),x1=min(w-1,(int)ceilf(max(A.x,max(B.x,C.x))));
 if(x1<x0)return;
 int y0=max(0,(int)floorf(min(A.y,min(B.y,C.y)))),y1=min(h-1,(int)ceilf(max(A.y,max(B.y,C.y))));
 if(y1<y0)return;
 V u=B-A,v=C-A;
 float d=u.x*v.y-u.y*v.x;
 if(fabsf(d)<1.e-4f)return;
 float inv=1.f/d;
 for(int y=y0;y<=y1;++y)for(int x=x0;x<=x1;++x){
  float px=x+.5f-A.x,py=y+.5f-A.y;
  float t=(px*v.y-py*v.x)*inv;if(t<0||t>1)continue;
  float q=(py*u.x-px*u.y)*inv;if(q<0||t+q>1)continue;
  float p=1.f-t-q;
  float z=1.f/(p/A.z+t/B.z+q/C.z);int idx=y*w+x;
  if(z>=depth[idx])continue;
  color[idx]=a.c*p+b.c*t+c.c*q;depth[idx]=z;
 }
}
extern "C" void start(int W,int H,float* cam){
 w=W;h=H;eye={cam[0],cam[1],cam[2]};aim=norm({cam[3],cam[4],cam[5]});rightv=norm(cross({0,0,1},aim));up=cross(aim,rightv);f=w*.5f/tanf(cam[6]*.008726646f);
 color.resize(w*h);depth.resize(w*h);
 for(int y=0;y<h;y++)for(int x=0;x<w;x++){
  V ray=aim+up*((h*.5f-y-.5f)/f)+rightv*((x+.5f-w*.5f)/f);
  int i=y*w+x;
  if(ray.z<0){float z=(.456f-eye.z)/ray.z;depth[i]=z;color[i]=V{16,103,114}+V{31,37,29}*std::clamp(z/500.f,0.f,1.f);}
  else{depth[i]=1.e8f;color[i]=V{207,225,230}-V{115,69,34}*std::clamp(ray.z*2.f,0.f,1.f);}
 }
}
extern "C" void terrain(uint16_t* hh,unsigned char *layers,int step){
 constexpr int S=1017;
 std::vector<Vertex> vv(S*S);
 auto hz=[&](int x,int y){return (hh[std::clamp(y,0,S-1)*S+std::clamp(x,0,S-1)]-32768)*.0078125f+1.f;};
 V swatch[]={{184,165,122},{239,211,154},{113,104,96},{89,142,137},{88,117,60}};
 for(int y=0;y<S;y+=step)for(int x=0;x<S;x+=step){
  int i=y*S+x;
  V n=norm({hz(x-1,y)-hz(x+1,y),hz(x,y-1)-hz(x,y+1),2});
  V base={0,0,0};
  for(int j=0;j<5;j++)base=base+swatch[j]*(layers[j*S*S+i]/255.f);
  vv[i]={project({x-508.f,y-508.f,hz(x,y)}),base*shade(n)};
  if(y&&x){Vertex a=vv[i-step],b=vv[i-step*S-step],c=vv[i-step*S];tri(a,b,c);tri(a,c,vv[i]);}
 }
}
extern "C" void mesh(int n,int count,int fmt,float *p,float *normal,unsigned char *ix,float *m){
 V off={m[0]/100,m[1]/100,m[2]/100},q={m[3],m[4],m[5]},base={m[10],m[11],m[12]};
 auto rot=[&](V a){V u=cross(q,a)*2;return a+u*m[6]+cross(q,u);};
 std::vector<Vertex> vv(n);
 for(int i=0;i<n;++i){
  V a={p[i*3]*m[7],p[i*3+2]*m[8],p[i*3+1]*m[9]};
  V b=norm(rot({normal[3*i]/m[7],normal[3*i+2]/m[8],normal[3*i+1]/m[9]}));
  vv[i]={project(rot(a)+off),base*shade(b)};
 }
 auto ind=[&](int j){return fmt==5125?((uint32_t*)ix)[j]:(fmt==5123?((uint16_t*)ix)[j]:ix[j]);};
 for(int j=0;j<count;j+=3)tri(vv[ind(j)],vv[ind(j+1)],vv[ind(j+2)]);
}
extern "C" void pixels(unsigned char*dest){
 for(int i=0;i<w*h;++i){
  V c=color[i];float z=depth[i];
  if(z<1.e7f){
   float haze=expf(-.0009f*z);
   c=c*haze+V{182,207,214}*(1-haze);
  }
  for(int j=0;j<3;j++)dest[3*i+j]=(unsigned char)std::clamp((&c.x)[j],0.f,255.f);
 }
}
