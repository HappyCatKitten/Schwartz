// Polar twilight for the flight course. All detail is fixed to directions in
// the sky, including the reflected view in the lake and polished metal.
vec3 polarHaze(vec3 ray) {
    float dusk = pow(sat(dot(ray.xz, uSun.xz)), 5.);
    return vec3(0.055, 0.102, 0.184) + dusk * vec3(0.121, 0.051, 0.036);
}

vec3 polarStars(vec3 ray) {
    // Stereographic projection keeps the size of a star isotropic as the
    // observer looks up, without a longitude seam or a pole singularity.
    vec2 p = ray.xz * (115. / (1. + ray.y));
    vec2 id = floor(p);
    vec2 seed = vec2(hash(id), hash(id + 134.2));
    vec2 q = fract(p) - (0.17 + 0.66 * seed);
    float k = hash(id - 55.6);
    float flare = pow(k, 19.);
    float width = (0.038 + 0.027 * flare) / (1. + ray.y);
    float d2 = dot(q,q) / sq(width);
    float power = sq(k) * (0.18 + 4.0 * flare);
    float light = power * (exp(-d2) + flare * 0.047 * exp(-0.15 * d2));
    vec3 tint = mix(vec3(0.51, 0.74, 1.), vec3(1., 0.87, 0.65), seed.y);
    return tint * light * smoothstep(0.12, 0.37, ray.y);
}

vec3 polarMoon(vec3 ray, float lod) {
    vec3 pole = unit(vec3(-0.66, 0.431, -0.699));
    float glow = dot(ray, pole);
    vec3 light = vec3(0.11, 0.16, 0.29) * exp((glow - 1.) * 156.);
    vec3 right = unit(cross(pole,vec3(0,1,0)));
    vec3 up = cross(right,pole);
    vec2 xy = vec2(dot(ray,right),dot(ray,up)) / 0.025;
    float radius = length(xy);
    if(glow > 0.9 && radius < 1.15) {
        float z = sqrt(max(0., 1. - sq(radius)));
        float phase = sat(dot(vec3(xy,z),vec3(0.81,-0.65,-0.076)));
        float edge = 0.035 + 0.05 * lod;
        float face = 1. - smoothstep(1.-edge, 1.+edge, radius);
        float seas = 0.53 * noise(xy * 2.9) + 0.32 * noise(xy * 7.8)
                   + 0.15 * noise(xy * 25.2);
        light += vec3(1.,0.94,0.77) * face * (0.133 + 4.3 * sqrt(phase)) *
                 (0.49 + 0.76 * smoothstep(0.38,0.65,seas));
    }
    return light;
}

vec3 polarCurtain(float az, float y, float layer, float t, float lod) {
    // Corrugation follows the field lines up the sheet. Two scales of
    // converging streamers mark the sharp folds on its lower, brighter rim.
    float field = 0.44 * sin(az + 0.12) - 0.02;
    float x = az + 0.43 * layer + field * y + 0.07 * sin(3. * az + t);
    float phi = 3. * x + 0.68 * sin(5. * x - t) + 1.4 * layer + t;
    float u = x + 0.044 * sin(9. * x + 1.28 * sin(phi)) +
              0.019 * sin(21. * x + 2.5 * sin(phi) + t);
    vec2 dir = vec2(cos(u),sin(u));
    float waves = noise(dir * 6.1 + t * 0.35);
    float tendrils = noise(dir * 23. + t * 0.22);
    float rim = 0.32 + 0.136 * layer + 0.091 * sin(4. * u - 1.19 + t * 0.4) +
                0.04 * sin(8. * u + 2.3 * layer + t) +
                0.067 * (waves - 0.5) + 0.015 * tendrils;
    float h = y - rim;
    float width = 0.127 + 0.139 * waves;
    float edge = 0.023 + 0.018 * lod;
    float band = smoothstep(-edge, 1.7 * edge, h) * exp(-max(0.,h) / width * 1.92);
    float haze = exp(-abs(h) * 9.);
    float detail = 0.47 + 0.78 * (0.67 * tendrils + 0.33 * waves);
    if(lod < 1. && h > -0.07 && uOptions.x > 0.) {
        float lines = 0.52 * noise(dir * 153. + t * 0.93) +
                      0.32 * noise(dir * 276. + t * 1.42) +
                      0.16 * noise(dir * 660. + t * 1.27);
        detail *= 0.55 + 1.51 * lines * lines;
    }
    float strength = sat(0.2 + 0.55 * sin(3. * u + 1.7 * layer + t * 0.68) +
                         0.67 * waves + 0.19 * cos(13. * u - t * 0.29));
    vec3 low = mix(vec3(0.028, 0.79, 0.398),vec3(0.022, 0.47, 0.52),layer);
    vec3 high = vec3(0.485, 0.087, 0.69);
    vec3 color = mix(low, high, smoothstep(0.022, width * 1.17, h));
    return (0.094 + 0.88 * strength) * (color * band * detail +
           mix(low, high, 0.42) * 0.17 * haze);
}

vec3 polarSky(vec3 ray, float lod) {
    float y = max(ray.y, 0.);
    float dusk = pow(sat(dot(ray.xz, uSun.xz)), 7.);
    vec3 horizon = vec3(0.138, 0.252, 0.397) + dusk * vec3(0.73, 0.22, 0.084);
    vec3 sky = vec3(0.0047, 0.0105, 0.039) + horizon * exp(-7.3 * y);
    sky += vec3(0.158, 0.046, 0.061) * exp(-sq((y - 0.158) / 0.101));
    if(y > 0.06 && lod < 4.) {
        float az = y < 0.995 ? atan(ray.x, -ray.z) : 0.;
        float t = 0.061 * uEye.w + 1.55;
        vec3 curtains = polarCurtain(az,y,0.,t,lod) +
                        0.74 * polarCurtain(az,y,1.,t * 0.68,lod);
        if(lod < 1. && uOptions.x >= 2.) {
            curtains += 0.30 * polarCurtain(az,y,1.43,3.8 - 0.39 * t,lod);
        }
        sky += curtains * (1. - smoothstep(0.75, 0.995, y)) *
               smoothstep(0.06, 0.2, y) * (1. - smoothstep(1.,4.,lod));
        if(lod < 0.5) {
            sky += polarStars(ray);
            vec2 q = ray.xy * vec2(5.,11.) + ray.z;
            float dust = 0.42 * noise(q) + 0.3 * noise(q*2.7 + 4.2) +
                         0.16 * noise(q*6.2) + 0.12 * noise(q*19.7);
            float galaxy = exp(-sq((dot(ray,vec3(-0.52,0.78,0.31)) - 0.12) * 8.));
            sky += vec3(0.052,0.057,0.091) * galaxy * smoothstep(0.24,0.82,dust);
        }
        sky += polarMoon(ray,lod);
    }
    return sky;
}
