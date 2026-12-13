// Glitch Blocks - Jumping slices
vec3 effect(vec2 uv) {
    float t = floor(time * 9.0);
    float row = floor(uv.y * mix(8.0, 28.0, hash(vec2(t, 1.0))));
    float hit = step(0.72, hash(vec2(row, t)));
    float shift = (hash(vec2(row, t + 3.0)) - 0.5) * 0.18 * hit;
    vec2 at = uv + vec2(shift, 0.0);
    vec3 c = vec3(cam(at + vec2(0.014 * hit, 0.0)).r, cam(at).g, cam(at - vec2(0.014 * hit, 0.0)).b);
    float block = step(0.965, hash(floor(uv * vec2(14.0, 9.0)) + t));
    return mix(c, c.brg * 1.3, block);
}
