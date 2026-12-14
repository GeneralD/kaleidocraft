// Sparkle - Twinkling stars
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    vec2 p = uv * vec2(uImageSize.x / uImageSize.y, 1.0) * 9.0;
    vec2 id = floor(p);
    vec2 d = fract(p) - 0.2 - 0.6 * vec2(hash(id), hash(id + 4.0));
    float blink = pow(max(0.0, sin(time * 2.5 + hash(id + 8.0) * 30.0)), 6.0);
    float star = 0.004 / (abs(d.x * d.y) * 60.0 + dot(d, d) + 0.002) * (1.0 - smoothstep(0.0, 0.2, length(d)));
    return c + vec3(1.0, 0.93, 0.7) * star * blink * step(0.45, hash(id + 2.0));
}
