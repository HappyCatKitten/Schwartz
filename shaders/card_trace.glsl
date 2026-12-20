// A lit texel refers to a finite projected surface, not the entire cell.
// Test its tangent plane against the interval actually crossed by the ray.
uniform sampler2D t54;
// @if radiosity
// The previous complete atlas uses a shared power-of-two exponent per
// texel. Fetch exactly one card, since its atlas neighbour can be far away.
uniform sampler2D t59;
vec3 cardIndirect(ivec2 card) {
    if(uCardBounce.x<.5)return vec3(0.);
    vec4 packedLight=texelFetch(t59,card,0);
    return packedLight.rgb*exp2(floor(255.*packedLight.w+.5)-32.);
}
// @end
vec4 traceSurface(vec3 p,vec3 n,vec3 ray,float limit,float cone,bool transfer,out float travel) {
    travel=0.;
    vec3 origin=(p-uCardOrigin.xyz)*uCardOrigin.w+n*.19;
    vec3 inverse=1./max(abs(ray),vec3(.000001));
    float t=.085;
    float end=limit*uCardOrigin.w;
// @if card_occluders
    vec3 p0=p+n*(.19/uCardOrigin.w);
    BoxHit hit=firstBox(p0,ray,limit,false);
    end=hit.distanceHit*uCardOrigin.w;
// @end
    int steps=uOptions.x>=3.?62:(uOptions.x>=2.?43:28);
    for(int k=0;k<62;++k) {
        if(k>=steps || t>end)break;
        vec3 point=origin+ray*t;
        if(!insideField(point))break;
        ivec4 record=gridRecord(ivec3(point));
        vec3 local=fract(point);
        float leave=cellExit(local,ray,inverse);
        if(record.w==0) {
// @if layered_cards
            CardPlane plane=rayCard(record,local,ray,leave,t,end);
            if(plane.area>0.) {
                ivec2 tap=plane.tap;
                ivec2 card=tap>>1;
                float h=plane.h;
                float slope=plane.slope;
                float coverage=smoothstep(.03,.7,plane.area)*smoothstep(.004,.19,abs(slope));
// @else
            ivec2 card=gridCard(record);
            int axis=int(texelFetch(t50,card,0).w*255.+.5);
            vec2 st=cardUV(local+.5*leave*ray,axis);
            ivec2 quadrant=ivec2(step(vec2(.5),st));
            // Iterate once if the plane crossing is on a different texel.
            for(int j=0;j<2;j++) {
                ivec2 tap=2*card+quadrant;
                vec4 surface=texelFetch(t52,tap,0);
                float alpha=texelFetch(t51,tap,0).a;
                if(surface.b<=0.||alpha<=0.)break;
                float height=(255.*alpha-1.)/254.;
                vec3 normal=unpackNormal(surface.rg);
                vec3 sampleAt=unpackAxes((vec2(quadrant)+.5)*.5,height,axis);
                float slope=dot(normal,ray);
                if(abs(slope)<.009)break;
                float h=dot(normal,sampleAt-local)/slope;
                if(h<-.048 || h>leave+.048 || t+h<.16 || t+h>end)break;
                vec2 at=clamp(cardUV(local+ray*h,axis),0.,1.);
                ivec2 q=ivec2(step(vec2(.5),at));
                if(j==0 && any(notEqual(q,quadrant))) {quadrant=q;continue;}
                float incidence=abs(slope);
                float coverage=smoothstep(.03,.7,surface.b)*smoothstep(.004,.19,incidence);
// @end
                vec3 value=decodeCardLight(texelFetch(t54,tap,0));
                float width=cone*(t+h);
                if(width>.08) {
                    // The four samples belong to the same patch. Different
                    // cards can occupy adjacent atlas addresses, so they
                    // must not be mixed by a hardware bilinear lookup.
                    vec3 sum=vec3(0.);
                    float count=0.;
                    for(int i=0;i<4;i++) {
                        ivec2 at=card*2+ivec2(i&1,i>>1);
                        vec4 neighbor=texelFetch(t54,at,0);
                        float area=neighbor.a>0.?texelFetch(t52,at,0).b:0.;
                        sum+=decodeCardLight(neighbor)*area;
                        count+=area;
                    }
                    value=mix(value,sum/max(.0001,count),smoothstep(.08,.75,width));
                }
                travel=(t+h)/uCardOrigin.w;
// @if radiosity
                // Diffuse transfer is oriented. A view through the back of
                // a thin card cannot pick up light from its front side.
                if(slope<0.)value+=cardIndirect(card);
                else if(transfer)value=vec3(0.);
// @end
                return vec4(value,coverage);
            }
        }
        t+=fieldStep(record,leave);
    }
// @if card_occluders
    if(hit.index>=0) {
        CardBox item=uBoxes[hit.index];
        travel=hit.distanceHit;
        vec3 light=item.base.rgb*(item.center.w*uCardLo.w);
        vec3 reflectance=item.base.rgb*item.base.w;
        if(any(greaterThan(reflectance,vec3(0.)))) {
            vec3 q=p0+ray*travel;
            light+=reflectance*cardIrradiance(origin+ray*end,q,hit.n);
        }
        // An opaque black hit still replaces the environment term.
        return vec4(min(vec3(255.),light),1.);
    }
// @end
    return vec4(0.);
}
