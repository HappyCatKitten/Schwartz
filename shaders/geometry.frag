in vec3 worldPos;
// @if stellar
#ifdef SOLID_ONLY
in vec3 localSurface;
#endif
// @end
in vec3 geometricNormal;
in vec2 st;
in vec3 vertexColor;
flat in float style;
flat in vec4 surface;
flat in vec4 colorId;
// @if textures
uniform sampler2DArray t0;
uniform sampler2DArray t1;
// @end
// @if flora
uniform sampler2DArray t3;
// @end
// @if texture_stream
uniform sampler2D t28;
uniform sampler2DArray t29;
// Resolve at the requested mip first. The slot may contain a coarser tile,
// in which case the fractional coordinate must be recomputed at its mip.
vec3 streamedColor(vec2 uv,vec2 dx,vec2 dy) {
    vec2 dims=uTiled.xy;
    float rho=max(length(dx*dims),length(dy*dims));
    int mip=int(clamp(floor(log2(max(1.,rho))),0.,uTiled.z));
    ivec2 base=ivec2(dims)/128;
    int flags=int(uTiled.w);
    vec2 coord=clamp((flags&1)==1 ? fract(uv) : uv,vec2(0.),vec2(.99999994));
    ivec2 tile=ivec2(coord*vec2(max(ivec2(1),base >> mip)));
    ivec4 page=ivec4(texelFetch(t28,tile+ivec2(0,base.y*mip),0)*255.+.5);
    int slot=page.x+256*page.y;
    ivec2 size=textureSize(t29,0).xy;
    ivec2 packing=max(ivec2(1),size/132);
    ivec2 cell=ivec2(slot%packing.x,(slot/packing.x)%packing.y);
    int layer=slot/(packing.x*packing.y);
    vec2 local=fract(coord*vec2(max(ivec2(1),base >> page.z)));
    vec2 at=(vec2(cell*132)+2.+128.*local)/vec2(size);
    vec3 rgb=textureLod(t29,vec3(at,float(layer)),0.).rgb;
    if((flags&2)==2) return rgb;
    // The lighting pass decodes the base attachment as sRGB.
    return mix(12.92*rgb,1.055*pow(rgb,vec3(1./2.4))-.055,step(vec3(.0031308),rgb));
}
// @if material_tiles
// Keep the lookup and packed BC3 channels in sync with texture_stream.wgsl.
void streamedMaterial(int id, vec2 uv, vec2 stx, vec2 sty, vec3 dx, vec3 dy,
        inout vec3 base, inout vec3 n, inout float rough, inout float metal,
        inout float glow, inout float ao) {
    int flags=int(uTiled.w);
    if(id >= (flags>>6))return;
    int grid=(flags>>2)&15;
    vec2 origin=vec2(id%grid,id/grid);
    vec2 image=uTiled.xy/float(grid);
    float rho=max(length(stx*image),length(sty*image));
    int mip=int(min(uTiled.z,log2(max(rho,1.))));
    ivec2 tiles=ivec2(uTiled.xy)/128;
    vec2 coord=(origin+clamp(uv,vec2(0),vec2(.999999)))/float(grid);
    ivec2 index=ivec2(coord*vec2(tiles>>mip))+ivec2(0,mip*tiles.y);
    ivec4 page=ivec4(texelFetch(t28,index,0)*255.+.5);
    int slot=page.x+256*page.y;
    ivec2 size=textureSize(t29,0).xy/2;
    ivec2 packing=size/132;
    ivec2 cell=ivec2(slot%packing.x,(slot/packing.x)%packing.y);
    float layer=float(slot/(packing.x*packing.y));
    vec2 resident=vec2(tiles>>page.z);
    vec2 inset=vec2(2.5*float(grid))/(128.*resident);
    vec2 safeUV=(origin+clamp(uv,inset,vec2(1)-inset))/float(grid);
    vec2 local=fract(safeUV*resident);
    vec2 at=(vec2(cell*132)+2.+128.*local)/(vec2(size)*2.);
    vec3 color=textureLod(t29,vec3(at,layer),0.).rgb;
    vec2 bump=textureLod(t29,vec3(at+vec2(.5,0),layer),0.).ag*2.-1.;
    vec4 mask=textureLod(t29,vec3(at+vec2(0,.5),layer),0.);
    vec4 emit=textureLod(t29,vec3(at+vec2(.5),layer),0.);
    base*=mix(color,emit.rgb,emit.a);
    glow+=emit.a*8.;
    ao*=mask.r;
    rough=max(.025,mask.a);
    metal=mask.b;
    float det=stx.x*sty.y-stx.y*sty.x;
    if(abs(det)>1e-14) {
        vec3 t=sign(det)*(dx*sty.y-dy*stx.y);
        vec3 b=sign(det)*(dy*stx.x-dx*sty.x);
        vec3 tangent=unit(t-n*dot(n,t));
        vec3 bitangent=cross(n,tangent)*sign(dot(cross(n,tangent),b));
        n=unit(tangent*bump.x+bitangent*bump.y+n*sqrt(max(0.,1.-dot(bump,bump))));
    }
}
// @end
// @end
layout(location=0) out vec4 baseColor;
layout(location=1) out vec4 normalMaterial;
layout(location=2) out vec4 identity;

// @if textures
struct Sample { vec3 base; vec3 n; float rough; };
vec2 planeCoord(vec3 p,int axis) {
    if(axis==0) return p.zy;
    if(axis==1) return p.xz;
    return p.xy;
}
Sample surfaceSample(vec3 p,vec3 dpdx,vec3 dpdy,vec3 n,float layer,float scale,float bump) {
    // @texture_layers
    vec3 w=abs(n);
    w*=w; w*=w;
    w=max(w-vec3(0.026),vec3(0));
    w/=max(w.x+w.y+w.z,0.001);
    vec3 base=vec3(0),gradient=vec3(0);
    float rough=0.;
    for(int i=0;i<3;i++) {
        if(w[i]<0.001) continue;
        vec3 coords=vec3(planeCoord(p,i)*scale,layer);
        vec2 dx=planeCoord(dpdx,i)*scale,dy=planeCoord(dpdy,i)*scale;
        base+=textureGrad(t0,coords,dx,dy).rgb*w[i];
        vec3 info=textureGrad(t1,coords,dx,dy).rgb;
        rough+=w[i]*info.b;
        vec2 t=(info.rg*2.-1.)*w[i];
        vec3 g=vec3(t.x,t.y,0.);
        if(i==0) g=g.zyx;
        if(i==1) g=g.xzy;
        gradient+=g;
    }
    gradient-=n*dot(gradient,n);
    return Sample(base,unit(n+bump*gradient),rough);
}
Sample blendSamples(Sample a,Sample b,float t) {
    return Sample(mix(a.base,b.base,t),unit(mix(a.n,b.n,t)),mix(a.rough,b.rough,t));
}
// A single planar projection for soil and mountain faces. Supplying the
// gradient analytically keeps mip selection valid at material boundaries.
Sample planar(vec3 p,vec3 dx,vec3 dy,vec3 n,float layer,float scale,float bump,vec3 u,vec3 v) {
    vec2 uv=vec2(dot(p,u),dot(p,v))*scale;
    vec2 du=vec2(dot(dx,u),dot(dx,v))*scale;
    vec2 dv=vec2(dot(dy,u),dot(dy,v))*scale;
    vec3 base=textureGrad(t0,vec3(uv,layer),du,dv).rgb;
    vec3 info=textureGrad(t1,vec3(uv,layer),du,dv).rgb;
    vec2 t=info.rg*2.-1.;
    vec3 gradient=u*t.x+v*t.y;
    gradient-=n*dot(gradient,n);
    return Sample(base,unit(n+bump*gradient),info.b);
}
// @if terrain
Sample terrain(vec3 p,vec3 dx,vec3 dy,vec3 n) {
    bool stage=uOptions.y>=1.5;
    if(stage && st.y< -0.5) {
        float tile=mod(floor(p.x)+floor(p.z),2.);
        vec3 base=mix(vec3(0.365,0.385,0.4),vec3(0.399,0.42,0.44),tile);
        return Sample(base,n,0.62);
    }
    if(stage && max(abs(p.x),abs(p.z-6.))<13.7) {
        // Scuffed, exposed-aggregate concrete on the firing apron.
        Sample slab=planar(p,dx,dy,n,2.,0.47,0.19,vec3(1,0,0),vec3(0,0,1));
        float grit=slab.base.g;
        float stain=0.66*noise(p.xz*0.28)+0.34*noise(p.xz*1.7);
        float scuff=textureGrad(t0,vec3(p.xz*0.184,3.),dx.xz*0.184,dy.xz*0.184).r;
        float dust=0.48+0.67*scuff+0.52*grit+0.18*stain;
        vec3 base=mix(vec3(0.34,0.38,0.415),vec3(0.465,0.459,0.44),stain)*dust;
        return Sample(base,slab.n,0.57+0.12*stain+0.15*grit);
    }
    bool desert=!stage && uOptions.y>0.5;
    float large=noise(p.xz*0.073+19.12);
    float micro=noise((p.xz+0.38*p.y)*0.82);
    float var=0.56*large+0.44*micro;
    float up=n.y+0.28*(var-0.52);
    float grass=smoothstep(0.56,0.89,up);
    // Material transitions stay anchored to the landscape as the camera moves.
    float broad=smoothstep(37.,94.,length(p.xz));
    float stoneLayer=desert ? 5. : 0.;
    Sample a=Sample(vec3(0.),n,0.88);
    if(broad<1.) {
        if(grass<0.999) {
            a=surfaceSample(p,dx,dy,n,stoneLayer,desert ? 0.091 : 0.146,1.08);
            a.base*=desert?vec3(1.34,1.21,1.09):vec3(1.41,1.5,1.61);
        }
        if(grass>0.001) {
            vec3 u=vec3(1,0,0),v=vec3(0,0,1);
            float wet=uLake.z>0.5 ? 1.-smoothstep(-0.2,0.7,p.y-uLake.x-0.3*var) : 0.;
            float path=desert ? 0. : max(st.x,wet);
            if(path>0.005 && path<0.98) path=smoothstep(0.,1.,path+(micro-0.5)*0.59);
            Sample b=Sample(vec3(0.),n,0.88);
            if(path<0.999) {
                b=planar(p,dx,dy,n,desert?6.:1.,desert?0.235:0.244,1.26,u,v);
                b.base*=desert?vec3(1.52,1.27,0.97):mix(vec3(0.72,0.92,1.08),vec3(1.34,1.38,1.59),var);
            }
            if(path>0.001) {
                Sample gravel=planar(p,dx,dy,n,2.,0.38,1.3,u,v);
                gravel.base*=mix(vec3(0.91,0.84,0.74),vec3(0.59,0.61,0.65),wet);
                gravel.rough=mix(gravel.rough,0.17,wet*0.91);
                b=blendSamples(b,gravel,path);
            }
            a=blendSamples(a,b,grass);
        }
    }
    if(broad>0.) {
        // Beyond the near cliffs, one oblique sample replaces repeated
        // projections and close ground overlays. Fold the projection
        // towards the basin so the inner cliff faces retain their detail.
        vec2 side=2.*step(vec2(0.),p.xz)-1.;
        vec3 u=desert ? vec3(0.84*side.x,0.,-0.54*side.y) : vec3(0.89*side.x,0.51,0.09);
        vec3 v=desert ? vec3(0.,1.,0.075) : vec3(0.1,0.58,0.91*side.y);
        Sample rock=planar(p,dx,dy,n,stoneLayer,desert?0.039:0.026,1.94,u,v);
        rock.base*=desert?vec3(1.21,1.14,1.03):vec3(1.26,1.43,1.67);
        vec3 cover=desert?vec3(0.59,0.37,0.23):mix(vec3(0.16,0.22,0.15),vec3(0.42,0.40,0.22),var);
        rock.base=mix(rock.base,cover,grass*(desert?0.1:0.28));
        a=blendSamples(a,rock,broad);
    }
    if(desert) {
        // Oxidised sandstone beds continue across vertical cliff faces.
        float bed=p.y+0.078*p.x+0.82*large+0.13*micro;
        float bands=noise(vec2(0.023*p.z,0.37*bed));
        float seam=smoothstep(0.44,0.47,abs(fract(bed*0.26)-0.5));
        vec3 pigment=mix(vec3(0.85,0.65,0.54),vec3(1.11,1.11,1.12),bands);
        a.base*=mix(pigment*(1.-0.19*seam),vec3(1.),grass*(1.-0.9*broad));
    } else if(broad>0. || p.y>uEffects.w-80.) {
        // Uncovered ribs and gullies. Curvature comes from the same
        // height samples used for collisions, so snow follows the land.
        vec2 fault=p.xz*vec2(0.206,0.101)+p.y*vec2(0.037,0.016);
        float crag=noise(fault+large*0.63);
        float crease=clamp(st.y,-0.23,0.29);
        a.base*=mix(1.,0.68+0.53*crag+0.31*micro-0.45*crease,broad);
        float drift=56.*crease+(large-0.5)*47.+(crag-0.5)*22.;
        float line=p.y-uEffects.w+drift+59.*(n.y-0.72);
        float slope=mix(n.y,a.n.y,0.52)+0.29*crease+(var-0.5)*0.31;
        float snow=smoothstep(-19.,6.,line)*smoothstep(0.51,0.76,slope);
        a.base=mix(a.base,vec3(0.86,0.92,0.99),snow);
        a.n=unit(mix(a.n,n,snow*0.55));
        a.rough=mix(a.rough,0.72,snow);
    }
    a.base*=0.85+0.27*large;
    return a;
}
// @end
// @end
// @if finishes
// Filter the fine bands as the projected footprint grows. The two
// projections wrap around the aperture without a hard planar seam.
void finishSurface(float layer, vec3 p, float footprint,
                   inout vec3 base, inout vec3 n, inout float rough) {
    vec2 uv=vec2(p.x+0.653*p.z,p.y-0.779*p.z);
    vec2 k=vec2(p.x-0.619*p.y,p.z+0.73*p.y);
    float broad=noise(uv*0.52)+noise(k*0.94)-1.;
    float cloud=noise(k*3.1+0.31*broad)+noise(uv*7.7)-1.;
    float detail=1.-smoothstep(0.005,0.043,footprint);
    float grain=(noise(uv*83.1)+noise(k*57.17)-1.)*detail;
    float pit=smoothstep(.43,.88,grain+0.21*cloud);
    float wear=0.;
    if (layer== -2.) {
        base*=0.974+0.065*broad+0.053*cloud+0.093*grain-0.25*pit;
        wear=0.081;
    } else if (layer== -3.) {
        float seam=noise(vec2(0.59*uv.x,9.*uv.y)+cloud*0.11+0.41*broad);
        base*=0.91+0.11*broad+0.061*cloud+0.163*grain+0.092*seam-0.27*pit;
        wear=0.095;
    } else if (layer== -4.) {
        float oxide=smoothstep(0.15,0.79,broad+.38*cloud+.36*grain);
        base=mix(base,vec3(.11,.40,.334),oxide*.73);
        rough=mix(rough,.81,oxide);
        wear=0.041;
    } else {
        vec2 fault=vec2(p.x+.71*p.z,p.y+0.081*p.x+0.13*broad);
        float strata=noise(fault*vec2(.13,2.7));
        float rib=noise(fault*vec2(.6,9.)+cloud*0.5);
        base*=vec3(.79,.71,.64)+vec3(.16,.18,.19)*(strata+rib+cloud+1.6*broad);
        base*=1.-0.19*smoothstep(.79,.96,strata);
        wear=0.24;
    }
    vec3 bump=vec3(grain,cloud*0.36,pit-grain*.55)*wear;
    n=unit(n+bump);
    rough=clamp(rough+wear*(cloud+grain),.03,1.);
}
// @end
// @if material_layers
#ifndef SC_SURFACES
layout(location=3) out vec4 irradiance;
#endif
// @end
void main() {
    vec3 p=worldPos;
// @if material_layers
    irradiance=vec4(0.);
// @else
// @if surfaces
#ifdef SC_SURFACES
    irradiance=vec4(0.);
#endif
// @end
// @end
// @if texture_stream
    vec2 stx=dFdx(st),sty=dFdy(st);
// @end
// @if material_graph
    // @material_derivatives
// @end
    vec3 dx=dFdx(p),dy=dFdy(p);
// @if material_layers
#ifdef SC_SURFACES
    vec2 ux=dFdx(st),uy=dFdy(st);
#endif
// @end
#ifdef MIRROR_PASS
    if(p.y<uLake.x-0.04) discard;
// @if weather
    if(uLake.z>1.5 && uLake.z<2.5 && p.y<uLake.x-0.001) discard;
// @end
#endif
// @if coatings
    vec3 coX=dFdx(coatPos),coY=dFdy(coatPos);
// @end
    vec3 n=unit(geometricNormal);
    vec3 base=colorId.rgb*vertexColor;
    float rough=surface.x, metal=surface.y, glow=surface.z;
    float dist=length(uEye.xyz-p);
    float ao=1.;
    float type=0.;
// @if stellar
#ifdef SOLID_ONLY
    vec2 cellX=dFdx(st),cellY=dFdy(st);
    vec3 surfaceFootprint=fwidth(localSurface);
    float bend=stellarBend(dFdx(n),dFdy(n));
#endif
// @end
// @if terrain
#if defined(LAND_ONLY) || defined(MIRROR_PASS)
    if(style==-1.) {
// @if textures
        Sample a=terrain(p,dx,dy,n);
        base=a.base; n=a.n; rough=a.rough;
// @else
        vec2 tile=floor(p.xz);
        float pattern=noise(p.xz*0.52)*0.07+noise(p.xz*0.067)*0.18;
        vec3 rock=vec3(0.35,0.325,0.32)+pattern;
        vec3 earth=uOptions.y<0.5?vec3(0.20,0.32,0.14):vec3(0.73,0.42,0.23);
        base=mix(rock,earth*(0.75+pattern),smoothstep(0.56,0.93,n.y));
        if(uOptions.y>=1.5)base=vec3(0.39,0.44,0.49)+0.026*mod(tile.x+tile.y,2.);
        rough=0.73;
// @end
        ao=vertexColor.r;
        if(uOptions.y>1.5)type=2.;
    }
#endif
// @end
// @if flora
#if defined(PLANT_ONLY) || defined(MIRROR_PASS)
// @end
    if(style<=-2.) {
// @if flora
        if(style==-3. || style==-6.) {
            vec4 mask=texture(t3,vec3(st,style==-3.?0.:1.),-0.8);
            if(mask.a<0.31) discard;
            base*=mask.rgb;
            ao=style==-3. ? 0.94-0.51*st.y : 0.83;
            type=1.;
        }
        if(style==-7.) {
            vec2 bark=st*vec2(43.,16.);
            base*=0.63+0.69*noise(bark+noise(bark*0.43));
            ao=0.67;
        }
        if(style==-2. || style==-5.) {
            n=unit(n+vec3(0.,0.36,0.));
            ao=mix(0.53,1.,smoothstep(0.,0.75,st.y));
            type=1.;
        }
// @end
        if(style==-4.) {
            n=unit(cross(dx,dy));
            base*=0.79+0.21*sin(st.x*30.);
            rough=0.71;
        }
        metal=0.;glow=0.;rough=0.8;
    }
// @if flora
#endif
// @end
#if defined(SOLID_ONLY) || defined(MIRROR_PASS)
    if(style==0. || style==8. || style==9.) {
        if(style!=0.)glow=0.;
// @if texture_stream
// @if material_tiles
        if(surface.w<=-6. && uTiled.w>=4.)
            streamedMaterial(int(-6.-surface.w),st,stx,sty,dx,dy,base,n,rough,metal,glow,ao);
        else
// @end
        if(surface.w == -6. && uTiled.x>0.)
            base*=streamedColor(st,stx,sty);
// @end
// @if finishes
        if(surface.w < -1.5 && surface.w > -5.5)
            finishSurface(surface.w,p,max(length(dx),length(dy)),base,n,rough);
// @end
// @if textures
        if(surface.w>=0.) {
            Sample a=surfaceSample(p,dx,dy,n,surface.w,surface.w==3.?0.63:0.276,1.12);
            if (surface.w==0.) {
                // Dark rock. Project a second, coarser fracture field to
                // break up repetition. Soil collects on exposed ledges.
                vec2 flow=p.xz*0.49+p.y*vec2(0.18,0.42);
                float fleck=noise(flow*4.9);
                float crag=noise(flow*0.48+0.48*fleck);
                float strata=noise(vec2(0.22*(p.x+p.z),p.y*1.6)+0.4*crag);
                float relief=0.88+0.49*crag+0.29*strata+0.15*fleck;
                a.base*=relief*vec3(0.96,1.02,1.09);
                float moss=smoothstep(0.47,1.15,n.y+crag*0.39+0.2*(fleck-0.7))*
                    smoothstep(0.92,2.4,p.y-uLake.x)*smoothstep(0.2,0.88,crag);
                a.base=mix(a.base,a.base*vec3(1.09,1.17,0.71)+vec3(0.056,0.093,0.012),moss);
            }
            n=a.n; base*=a.base;
            rough=clamp(a.rough*rough*1.35,0.06,1.);
            if(uLake.z>0.5) {
                float wet=1.-smoothstep(0.0,0.98,p.y-uLake.x+0.25*noise(p.xz*2.7));
                base*=1.-0.32*wet;
                rough=mix(rough,0.17,wet);
            }
        }
// @end
// @if coatings
        if(style==9. && any(lessThan(vertexColor,vec3(.999))))base=vertexColor;
        if(style==8. || style==9.) {
            coatSurface(style==9.,dx,dy,coX,coY,n,base,rough,metal);
// @if material_layers
            float water=0.;
// @if weather
            water=uWeather.y*(.69+.31*uWeather.x);
// @end
            if(style==8.)irradiance=encodeLayer(n,dx,vec4(.9,.17,0,0),water,0.);
// @end
        }
// @end
// @if surfaces
#ifdef SC_SURFACES
    } else if(style>=32.) {
// @if upscale
        type=floor(colorId.a/65536.);
// @end
        uvMaterial(int(style)-32,int(mod(colorId.a,65536.)),p,st,vertexColor.xy,colorId.rgb,
            dx,dy,
// @if material_layers
            ux,uy,
// @end
            base,n,rough,metal,glow,ao,type);
// @if instancing
        if(colorId.a==60007.)ao*=surface.y;
// @end
#endif
// @end
// @if material_graph
    // @material_styles
// @end
    } else if(style>0.) {
        base=vertexColor;
        if(style==3. || style==4.) {
            if(style==4.) base*=colorId.rgb;
            rough=0.24;metal=0.;
        } else {
            glow=0.;
            if(style==6.) base*=colorId.rgb;
            if(style==2.) {metal=0.84;rough=0.41;}
            if(style==1.) {metal=0.31;rough=0.54;}
            if(style==5.) {metal=0.03;rough=0.82;}
            if(style==7.) {
                vec2 grid=fract(p.xz*vec2(23.,7.));
                float slit=smoothstep(0.45,0.49,max(abs(grid.x-0.5),abs(grid.y-0.5)));
                base*=mix(0.48+0.52*slit,0.87,smoothstep(3.,16.,dist));
                rough=0.58;metal=0.7;
            }
// @if textures
            if(style!=5. && dist<185.) {
                Sample rust=surfaceSample(p,dx,dy,n,3.,0.37,0.59);
                float dirt=0.65*rust.base.r+0.35*noise(p.xz*0.84+p.y*0.51);
                base*=clamp(0.56+0.97*dirt,0.41,1.28);
                float wear=smoothstep(0.47,0.69,dirt)*0.74;
                base=mix(base,rust.base,wear);
                rough=mix(rough,0.81,wear);
                n=rust.n;
            }
// @end
        }
    }
#endif
// @if stellar
#ifdef SOLID_ONLY
    if(uStar.w>0. && style>0. && style<=16.) {
        vec2 cellFootprint=abs(cellX)+abs(cellY);
        solarFinish(style,localSurface,surfaceFootprint,st,cellFootprint,
                    dot(n,unit(uEye.xyz-p)),cellX,cellY,dx,dy,n,base,rough,metal,glow,ao);
        rough=stellarRoughness(rough,metal,cellFootprint,bend);
    }
#endif
// @end
    if(length(n)<0.1) n=vec3(0,1,0);
    baseColor=vec4(clamp(base,0.,1.),ao);
    normalMaterial=vec4(packNormal(n),clamp(rough,0.045,1.),metal);
    float actorId=colorId.a;
// @if upscale
    float record=floor(actorId/65536.);
    if(record>2.)type=record;
    actorId-=record*65536.;
// @end
    identity=vec4(mod(actorId,256.)/255.,floor(actorId/256.)/255.,log2(1.+max(0.,glow))/8.,type/255.);
}
