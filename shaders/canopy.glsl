// Imported vegetation reserves bits 7 and 8 for leaves and flower atlases.
// Mips preserve the artist's coverage at the original cutoff. Only spread
// the decision within the footprint of that contour. A stable sequence
// in the shadow atlas gives PCF fractional coverage without shadow crawl.
bool canopyCutout(float opacity,float cutoff,float extent,vec2 pixel,float phase) {
    float edge=min(.20,.43*extent)*uCanopy.w;
    float threshold=fract(grain(pixel)+phase)-.5;
    return opacity<cutoff+edge*threshold;
}
