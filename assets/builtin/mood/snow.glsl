// Snow - Falling snowflakes
vec3 effect(vec2 uv) {
    vec3 c = cam(uv) * vec3(0.92, 0.97, 1.08) + 0.03;
    vec2 q = uv * vec2(uImageSize.x / uImageSize.y, 1.0);
    float snow = 0.0;
    for (int i = 1; i <= 4; i++) {
        float n = float(i);
        vec2 p = q * (7.0 + n * 5.0) + vec2(sin(time * 0.6 + n) * 0.8, time * (1.2 + n * 0.5));
        vec2 id = floor(p);
        vec2 at = vec2(hash(id + n), hash(id + n + 9.0)) * 0.6 + 0.2;
        snow += (1.0 - smoothstep(0.03, 0.13, distance(fract(p), at))) * step(0.35, hash(id + n * 3.0));
    }
    return mix(c, vec3(1.0), clamp(snow, 0.0, 0.95));
}
