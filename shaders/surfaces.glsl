// Material records stay in linear colour. The deferred base attachment
// stores sRGB, with material occlusion in the alpha channel.
#ifdef SC_SURFACES
uniform sampler2DArray t33; // sRGB albedo, linear AO
uniform sampler2DArray t34; // tangent normal XY, roughness, metallic
uniform sampler2DArray t35; // radiance, paint mask or opacity
uniform sampler2DArray t36; // sRGB decals, linear opacity
uniform sampler2DArray t37; // baked illumination
uniform sampler2D t38;
layout(location=3) out vec4 irradiance;
in vec4 tangentSign;
vec4 recordAt(int index) {
    return texelFetch(t38,ivec2(index&255,index>>8),0);
}
vec3 encodeSurface(vec3 c) {
    c=max(vec3(0.),c);
    return mix(12.92*c,1.055*pow(c,vec3(1./2.4))-.055,step(vec3(.0031308),c));
}
void addPaint(int first, int count,vec3 p,vec3 dx,vec3 dy,
// @if material_layers
    vec3 n,inout vec4 optics,inout float water,
// @end
    inout vec3 albedo,inout vec3 radiance,inout float rough,inout float metal) {
    for(int i=0;i<count;++i) {
        int address=int(recordAt(first+(i>>2))[i&3]);
        vec4 row0=recordAt(address),row1=recordAt(address+1),row2=recordAt(address+2);
        vec4 w=vec4(p,1.);
        vec3 q=vec3(dot(w,row0),dot(w,row1),dot(w,row2));
// @if material_layers
        mat3 axes=mat3(row0.xyz,row1.xyz,row2.xyz);
        vec3 width=max(vec3(.0001),abs(dx*axes)+abs(dy*axes));
        vec3 span=clamp((1.-abs(q))/width+.5,vec3(0.),min(vec3(1.),2./width));
        if(any(lessThanEqual(span,vec3(0.))))continue;
        q=.5*(max(vec3(-1),q-.5*width)+min(vec3(1),q+.5*width));
// @else
        if(any(greaterThan(abs(q),vec3(1.))))continue;
// @end
        vec4 tint=recordAt(address+3),emission=recordAt(address+4);
        vec2 uv=vec2(.5)+vec2(.5,-.5)*q.yz;
        vec2 sx=vec2(.5,-.5)*vec2(dot(dx,row1.xyz),dot(dx,row2.xyz));
        vec2 sy=vec2(.5,-.5)*vec2(dot(dy,row1.xyz),dot(dy,row2.xyz));
        vec4 paint=textureGrad(t36,vec3(uv,tint.a),sx,sy);
        vec2 options=recordAt(address+5).xy;
        // Restore straight colour before fading the decal projector. Glyph
        // edges were premultiplied in linear light for texture filtering.
        vec3 ink=options.y>0.?min(vec3(1.),paint.rgb/max(paint.a,1./255.)):paint.rgb;
        if(options.x>0.)paint.a*=sat((1.-abs(q.x))*options.x);
// @if material_layers
        vec2 face=recordAt(address+5).zw;
        paint.a*=span.x*span.y*span.z;
        if(face.x>0.)paint.a*=smoothstep(0.,face.x,abs(dot(n,unit(row0.xyz))));
        float preserve=1.-paint.a*sat(face.y);
        optics*=vec4(preserve,1.,preserve,1.);
        water*=preserve;
// @end
        albedo=mix(albedo,tint.rgb*ink,paint.a);
        radiance+=emission.rgb*ink*paint.a;
        rough=mix(rough,emission.a<0.?ink.r:emission.a,paint.a);
        metal*=1.-paint.a;
    }
}
// @if landscapes
#ifdef SC_LANDSCAPES
uniform sampler2DArray t42;
void landscapeSurface(vec2 uv,vec2 atlas,vec3 p,inout vec3 albedo,inout vec3 n,
    inout float ao,inout float rough,inout float metal) {
    vec4 paint=texture(t42,vec3(atlas,0.));
    paint.a=max(0.,paint.a-1./255.);
    float residual=max(0.,1.-dot(paint,vec4(1.)));
    float sum=0.;
    vec2 shift=vec2(0.);
    vec2 dx=dFdx(uv),dy=dFdy(uv);
    albedo=vec3(0.);ao=0.;rough=0.;metal=0.;
    for(int i=0;i<5;i++){
        if(i>=int(uLand[1].z))break;
        float coverage=i==4?residual:paint[i];
        if(coverage<.001)continue;
        float scale=i==4?uLand[1].w:uLand[2][i];
        vec3 coord=vec3(uv*scale,float(i));
        vec4 a=textureGrad(t33,coord,dx*scale,dy*scale);
        vec4 b=textureGrad(t34,coord,dx*scale,dy*scale);
        float weight=coverage;
        if(coverage<.999) {
            float height=textureGrad(t35,coord,dx*scale,dy*scale).r;
            weight*=.65+.7*height;
        }
        albedo+=weight*a.rgb;
        shift+=weight*(2.*b.xy-1.);
        ao+=weight*a.a;
        rough+=weight*b.z;
        metal+=weight*b.a;
        sum+=weight;
    }
    float inv=1./max(sum,.0001);
    // Multi-scale tonal variation reduces obvious texture repeats.
    vec2 q=p.xz;
    float grain=noise(.021*q)*.9+noise(.163*q)*.65+noise(q*.811)*.31;
    albedo*=inv*(.78+.23*grain);
    rough*=inv;metal*=inv;ao*=inv;
    shift*=inv;
    vec3 t=unit(vec3(1.,0.,0.)-n.x*n);
    n=unit(n*sqrt(max(.025,1.-dot(shift,shift)))+shift.x*t+shift.y*cross(t,n));
}
#endif
// @end
// The normal-map mip chain carries unresolved normal variance. Add only
// the variation visible across this pixel, including curvature, blended
// layers and ripples. A box footprint has variance 1/12 per axis; split
// it across the two isotropic slope components and cap silhouette spikes.
float filteredRoughness(vec3 n,float rough) {
    vec3 nx=dFdx(n),ny=dFdy(n);
    float variance=min(.0081,(dot(nx,nx)+dot(ny,ny))*(1./24.));
    return sqrt(sqrt(min(1.,sq(sq(sat(rough)))+variance)));
}
vec3 surfaceNormal(vec3 n,vec2 xy,float scale) {
    vec3 t=tangentSign.xyz-n*dot(n,tangentSign.xyz);
    if(dot(t,t)<1.e-8)t=cross(abs(n.z)<.95?vec3(0,0,1):vec3(0,1,0),n);
    t=unit(t);
    vec3 b=cross(n,t)*(tangentSign.w<0.?-1.:1.);
    // Change the tangent slope without flattening steep normals to the
    // horizon when the artist turns up the normal map strength.
    float z=sqrt(max(.001,1.-dot(xy,xy)));
    return unit(n*z+(t*xy.x+b*xy.y)*scale);
}
// @if canopy
#ifdef SC_LANDSCAPES
// Estimate a thin sheet's RGB transmission from the authored map. Some
// atlases pack scalar translucency in B, others supply a direct linear RGB
// response. The extra mask separates petals and leaves on the same card.
vec3 canopyTransfer(int mode,vec3 pigment,vec3 map) {
    vec3 dye=sqrt(max(pigment,vec3(0.)));
    if((mode&512)==0)return min(vec3(1.),map+.09*dye);
    float petal=(mode&256)!=0?smoothstep(.18,.75,map.g):0.;
    vec3 spectrum=mix(vec3(.76,.88,.48),vec3(1.,.79,.56),petal);
    float power=mix(.14,.92,sat(map.b));
    return min(vec3(1.),dye*spectrum*power*(1.+.38*petal));
}
#endif
// @end
void uvMaterial(int index,int id,vec3 p,vec2 uv,vec2 uv1,vec3 tint,vec3 dx,vec3 dy,
// @if material_layers
    vec2 ux,vec2 uy,
// @end
    inout vec3 base,inout vec3 n,inout float rough,inout float metal,
    inout float glow,inout float ao,inout float kind) {
    vec4 header=recordAt(0);
    if(index>=int(header.x)) {base=tint;return;}
    int offset=1+3*index;
    vec4 color=recordAt(offset),props=recordAt(offset+1),flags=recordAt(offset+2);
    int mode=int(flags.x);
    vec3 geometric=n;
    bool cutout=false;
// @if canopy
#ifdef SC_LANDSCAPES
    bool plant=(mode&384)!=0;
    vec3 transferMap=vec3(0.);
#endif
// @end
    vec3 albedo=color.rgb,light=albedo*props.w;
    rough=props.y;
    metal=props.z;
// @if landscapes
#ifdef SC_LANDSCAPES
    if((mode&32)!=0)landscapeSurface(uv,uv1,p,albedo,n,ao,rough,metal);
    else
#endif
// @end
    if(color.w>=0.) {
        vec3 coord=vec3(uv*flags.zw,color.w);
// @if material_layers
        vec2 tx=ux*flags.zw,ty=uy*flags.zw;
        vec4 a=textureGrad(t33,coord,tx*.840896415,ty*.840896415);
        vec4 b=textureGrad(t34,coord,tx,ty);
        vec4 c=textureGrad(t35,coord,tx*.840896415,ty*.840896415);
// @else
        vec4 a=texture(t33,coord,-.25);
        vec4 b=texture(t34,coord);
        vec4 c=texture(t35,coord,-.25);
// @end
        cutout=(mode&1)!=0 && c.a<flags.y;
// @if canopy
#ifdef SC_LANDSCAPES
        if(plant) {
            transferMap=c.rgb;
            float phase=0.;
// @if taa
            phase=uResolve.z*uSize.x;
// @end
            if((mode&1)!=0)
                cutout=canopyCutout(c.a,flags.y,fwidth(c.a),gl_FragCoord.xy,phase);
        }
#endif
// @end
        albedo*=a.rgb;
        ao=a.a;
        if((mode&2)!=0)albedo*=c.a;
// @if landscapes
#ifdef SC_LANDSCAPES
        if(uLand[1].x>0.)c.rgb=toLinear(c.rgb);
#endif
// @end
        light=c.rgb*props.w;
        rough*=b.z;
        metal*=b.w;
        n=surfaceNormal(n,b.xy*2.-1.,props.x);
    }
// @if material_layers
    vec4 optics=vec4(0.);
    float water=0.;
    int extra=int(recordAt(int(header.y)).x);
    if(extra>0) {
        int start=extra+3*index;
        optics=recordAt(start);
        vec4 detail=recordAt(start+1),blend=recordAt(start+2);
        water=blend.w;
        if(detail.x>=0.) {
            vec3 at=vec3(uv*detail.yz,detail.x);
            vec2 tx=ux*detail.yz,ty=uy*detail.yz;
            vec4 relief=textureGrad(t34,at,tx,ty);
            if(detail.w>0.)n=surfaceNormal(n,relief.xy*2.-1.,detail.w);
            if(blend.x>0.) {
                vec4 top=textureGrad(t33,at,tx,ty);
                float height=textureGrad(t35,at,tx,ty).a;
                float w=blend.x*exp2(4.*blend.y*(height-blend.z));
                float mask=w/(1.-blend.x+w);
                albedo=mix(albedo,top.rgb,mask);
                ao=mix(ao,top.a,mask);
                rough=sqrt(sqrt(mix(sq(sq(sat(rough))),sq(sq(relief.z)),mask)));
                metal=mix(metal,relief.w,mask);
                optics*=vec4(1.-mask,1.,1.-mask,1.);
            }
        }
        albedo*=1.-.29*water*(1.-sat(metal));
    }
// @end
    albedo*=tint;
    bool twoSided=(mode&68)!=0;
// @if canopy
#ifdef SC_LANDSCAPES
    if(plant && uCanopy.x>0.)twoSided=true;
#endif
// @end
    if(twoSided) {
        vec3 eye=uEye.xyz;
#ifdef MIRROR_PASS
        eye.y=2.*uLake.x-eye.y;
#endif
        if(dot(geometric,eye-p)<0.)n=-n;
// @if canopy
#ifdef SC_LANDSCAPES
        if(plant && uCanopy.x>0.) {
            // Grazing perturbations can still point behind the visible
            // side after the card flips. Keep their tangential detail.
            vec3 view=unit(eye-p);
            n=unit(n+view*max(.028-dot(n,view),0.));
        }
#endif
// @end
        if((mode&4)!=0)kind=1.;
    }
    if((mode&8)!=0) light*=max(0.,sin(TAU*uEye.w));
    if(id<=int(header.z)) {
        int i=int(header.y)+2*id;
        vec4 rect=recordAt(i),refs=recordAt(i+1);
        if(refs.w>0.) {
            if(refs.y>0.)addPaint(int(refs.x),int(refs.y),p,dx,dy,
// @if material_layers
                n,optics,water,
// @end
                albedo,light,rough,metal);
            if(refs.z>=0.) {
                vec2 at=rect.xy+uv1*rect.zw;
                vec4 atlas=textureLod(t37,vec3(at,refs.z),0.);
                // Alpha 0 marks dynamic objects. The lower half is a set
                // of sun and sky transfer coefficients. The upper half
                // carries a fully resolved RGB irradiance and specular AO.
                irradiance=vec4(atlas.rgb,.006+.49*atlas.a);
                if(refs.w>1.) {
                    vec3 local=textureLod(t37,vec3(at,refs.z+1.),0.).rgb;
                    vec3 bounced=(exp2(local*14.)-1.)/32.;
                    vec3 sky=vec3(.49,.70,.96)*atlas.r;
                    vec3 indirect=mix(vec3(.025,.034,.049),vec3(.08,.084,.085),n.y*.5+.5)*atlas.a;
                    bounced+=(sky+indirect)*skyLight()+uSunColor.rgb*uSun.w*sq(atlas.b)/PI;
                    float specAO=specularVisibility(irradiance);
                    irradiance=vec4(log2(1.+32.*bounced)/14.,.5+.5*specAO);
                }
            }
        }
    }
    if((mode&16)!=0 && header.w>0.) {
        vec2 s=p.xz;
        vec2 v=vec2(noise(s*.71),noise(s*.47+19.));
        float puddle=noise(s*.53+v*.85)*.65+.24*noise(s*1.52)+.11*noise(s*6.51);
        float wet=sat(header.w)*smoothstep(.2,.8,n.y);
        float still=smoothstep(.45,.56,puddle)*wet;
// @if material_layers
        water=max(water,still);
// @end
        rough=mix(rough,mix(.32,.08,still),wet);
        albedo*=1.-.33*wet;
        n=unit(mix(n,vec3(0.,1.,0.),.91*still));
// @if weather
        vec2 ripple=weatherRipples(p.xz,length(p-uEye.xyz));
        n=unit(n+vec3(ripple.x,0.,ripple.y)*(.08+.39*still));
// @end
    }
// @if canopy
#ifdef SC_LANDSCAPES
    if(plant && uCanopy.x>0. && irradiance.a==0.) {
        // RGB is unused on dynamically lit receivers. Leave alpha zero
        // so other lighting passes still recognize an unbaked surface.
        irradiance.rgb=canopyTransfer(mode,albedo,transferMap);
        kind=1.;
    }
#endif
// @end
    // Derivatives require the entire fragment quad, including cutout edges.
// @if material_layers
    float before=sq(sq(sat(rough)));
// @end
    rough=filteredRoughness(n,rough);
    if(cutout)discard;
    float strength=max(max(light.r,light.g),light.b);
    if(strength>.0001){
        vec3 chroma=light/strength;
        // Unbaked pixels can retain full chromaticity and motion IDs
        // together. Canopy transfer owns the unbaked RGB when enabled.
        bool spare=irradiance.a==0.&&kind!=1.;
// @if canopy
#ifdef SC_LANDSCAPES
        spare=spare&&uCanopy.x==0.;
#endif
// @end
        if(spare){
            irradiance=vec4(chroma,0.);
        }else if(kind==0.){
            // Reserve 195..254 for emission chromaticity. The three outer
            // faces of a 5x6x4 RGB lattice have exactly 60 distinct colours.
            vec3 q=floor(sqrt(clamp(chroma,0.,1.))*vec3(4.,5.,3.)+.5);
            if(q.g==5.)kind=195.+4.*q.r+q.b;
            else if(q.r==4.)kind=215.+4.*q.g+q.b;
            else kind=235.+4.*q.g+q.r;
        }else{
            // Motion and foliage already need this byte.
            albedo=mix(albedo,chroma,min(1.,strength*3.));
        }
    }
// @if material_layers
    if(all(equal(irradiance,vec4(0.))) && kind!=1.) {
        float variance=max(0.,sq(sq(rough))-before);
        irradiance=encodeLayer(n,tangentSign.xyz,optics,water,variance);
    }
// @end
    base=encodeSurface(albedo);
    glow=strength;
}
#endif
