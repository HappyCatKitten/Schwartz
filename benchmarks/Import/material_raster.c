/* Tiny CPU visibility pass for unlit import diagnostics. No graphics API or editor. */
#include <math.h>
#include <stdint.h>

typedef struct { double x, y, z, u, v; } Vertex;

static Vertex interpolate(Vertex a, Vertex b, double f) {
    return (Vertex){a.x+(b.x-a.x)*f,a.y+(b.y-a.y)*f,a.z+(b.z-a.z)*f,
                    a.u+(b.u-a.u)*f,a.v+(b.v-a.v)*f};
}

static Vertex project(Vertex v, double focal, int width, int height) {
    double iz = 1.0 / v.z;
    return (Vertex){width*0.5 + focal*v.x*iz, height*0.5 - focal*v.y*iz,
                    iz, v.u*iz, v.v*iz};
}

static void triangle(Vertex a, Vertex b, Vertex c, int width, int height,
                     float *depth, float *uv, int32_t *surface, int32_t slot) {
    const double area = (b.x-a.x)*(c.y-a.y) - (b.y-a.y)*(c.x-a.x);
    if (!isfinite(area) || fabs(area) < 1e-10) return;
    double left = fmax(0., ceil(fmin(a.x, fmin(b.x, c.x))-.5));
    double right = fmin(width-1., floor(fmax(a.x, fmax(b.x, c.x))-.5));
    double top = fmax(0., ceil(fmin(a.y, fmin(b.y, c.y))-.5));
    double bottom = fmin(height-1., floor(fmax(a.y, fmax(b.y, c.y))-.5));
    if (left > right || top > bottom) return;
    for (int y=(int)top; y<=bottom; y++) {
        for (int x=(int)left; x<=right; x++) {
            double px=x+.5-a.x, py=y+.5-a.y;
            double v = (px*(c.y-a.y) - py*(c.x-a.x))/area;
            double w = (py*(b.x-a.x) - px*(b.y-a.y))/area;
            double u = 1.-v-w;
            if (u < -1e-10 || v < -1e-10 || w < -1e-10) continue;
            const int i = y*width+x;
            double z = u*a.z + v*b.z + w*c.z;
            if (z <= depth[i]) continue;
            depth[i] = (float)z;
            uv[2*i] = (float)((u*a.u+v*b.u+w*c.u)/z);
            uv[2*i+1] = (float)((u*a.v+v*b.v+w*c.v)/z);
            surface[i] = slot;
        }
    }
}

/* Clip against the camera first. Near-plane intersections carry linearly interpolated UVs. */
int raster(const Vertex *vertices, int nv, const uint32_t *index, int faces,
           double focal, int width, int height, float *depth, float *uv,
           int32_t *surface, int32_t slot) {
    const double near = .03;
    if (width < 1 || height < 1 || width > 8192 || height > 8192 || nv < 3) return 1;
    for (int face=0; face<faces; face++, index+=3) {
        if (index[0] >= (uint32_t)nv || index[1] >= (uint32_t)nv || index[2] >= (uint32_t)nv)
            return 2;
        Vertex clip[4];
        int n=0;
        for (int j=0; j<3; j++) {
            Vertex a=vertices[index[(j+2)%3]], b=vertices[index[j]];
            if ((a.z >= near) != (b.z >= near))
                clip[n++]=interpolate(a,b,(near-a.z)/(b.z-a.z));
            if (b.z >= near) clip[n++]=b;
        }
        for (int j=0; j<n; j++) clip[j]=project(clip[j],focal,width,height);
        for (int j=2; j<n; j++)
            triangle(clip[0],clip[j-1],clip[j],width,height,depth,uv,surface,slot);
    }
    return 0;
}
