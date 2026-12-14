// Compression - Blocky, over-squeezed video
vec3 effect(vec2 uv) {
    float size = 8.0 * max(1.0, uImageSize.y / 480.0);
    vec2 p = uv * uImageSize / size;
    vec2 id = floor(p);
    vec2 f = fract(p);
    vec2 s = size / uImageSize;
    vec2 base = id * s;
    vec3 low = mix(cam(base + s * 0.25), cam(base + s * vec2(0.75, 0.25)), f.x);
    vec3 high = mix(cam(base + s * vec2(0.25, 0.75)), cam(base + s * 0.75), f.x);
    vec3 c = floor(mix(low, high, f.y) * 10.0 + 0.5) / 10.0;
    // Now and then a block keeps a part of the picture from somewhere near.
    float t = floor(time * 2.0);
    vec2 moved = (vec2(hash(id + t + 1.0), hash(id + t + 2.0)) - 0.5) * s * 3.0;
    return mix(c, cam(uv + moved), step(0.93, hash(id + t)));
}
