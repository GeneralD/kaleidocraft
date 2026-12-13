// Hearts - Floating hearts
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    vec2 q = uv * vec2(uImageSize.x / uImageSize.y, 1.0);
    for (int i = 1; i <= 3; i++) {
        float n = float(i);
        vec2 p = q * (4.0 + n * 2.0) + vec2(sin(time * 0.7 + n * 2.0) * 0.4, -time * (0.6 + n * 0.25));
        vec2 id = floor(p);
        vec2 d = fract(p) - 0.5 - (vec2(hash(id + n), hash(id + n + 5.0)) - 0.5) * 0.4;
        float a = hash(id + 11.0) * 6.28 + time * (hash(id) - 0.5) * 3.0 * 0.0;
        d = mat2(cos(a), sin(a), -sin(a), cos(a)) * d;
        float m = step(pow(d.x * d.x + d.y * d.y - 0.04, 3.0) - d.x * d.x * d.y * d.y * d.y, 0.0) * step(0.55, hash(id + n * 7.0));
        c = mix(c, vec3(1.0, 0.25 + 0.3 * hash(id + n), 0.5), clamp(m, 0.0, 1.0));
    }
    return c;
}
