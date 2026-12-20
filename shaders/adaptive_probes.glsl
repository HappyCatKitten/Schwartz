// Additional columns store one extra probe per selected tile. Keep a
// reduced budget distributed across the screen with rotated bin centres.
ivec2 extraCell(ivec2 slot) {
    ivec4 count=ivec4(uAdaptive);
    int col=slot.x-count.x;
    if(col*count.w+slot.y>=count.z)return ivec2(-1);
    if(count.y==count.x)return ivec2(col,slot.y);
    int x=(2*col+1)*count.x/(2*count.y);
    return ivec2((x+11*slot.y)%count.x,slot.y);
}
ivec2 extraSlot(ivec2 cell) {
    ivec4 count=ivec4(uAdaptive);
    if(any(lessThan(cell,ivec2(0)))||any(greaterThanEqual(cell,count.xw)))return ivec2(-1);
    if(count.y==count.x)return cell+ivec2(count.x,0);
    int x=(cell.x+count.x-(11*cell.y)%count.x)%count.x;
    int col=(2*x+1)*count.y/(2*count.x);
    ivec2 slot=ivec2(count.x+col,cell.y);
    return extraCell(slot).x==cell.x?slot:ivec2(-1);
}
ivec2 extraPixel(ivec2 cell,float code) {
    int key=int(round(code*255.))-1;
    return cell*int(uCardFlags.z)+ivec2(key%16,key/16);
}
vec2 extraUV(ivec2 pixel) {
    return (vec2(pixel)+.5)*uSize.zw;
}
// Both tangent planes must agree at corners and grazing silhouettes.
float probeAgreement(vec3 n,vec3 m,vec3 delta,float z) {
    float gap=max(abs(dot(n,delta)),abs(dot(m,delta)))/(.020+.0035*z);
    return sq(sq(sat(dot(n,m))))/(1.+sq(sq(gap)));
}
