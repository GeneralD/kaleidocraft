// Hyperspace - Stars rush past
vec3 effect(vec2 uv) {
    vec3 c = cam(uv) * 0.8 + vec3(0.02, 0.03, 0.08);
    vec2 q = centred(uv);
    float r = length(q);
    float turn = atan(q.y, q.x) / 6.2831 * 40.0;
    for (int i = 0; i < 3; i++) {
        float n = float(i);
        float slice = floor(turn + n * 0.37);
        float s = hash(vec2(slice, n));
        float at = fract(s * 7.0 + time * (0.3 + s * 0.5));
        float far = at * at * 0.9;
        float streak = smoothstep(far - 0.08 * at, far, r) * (1.0 - smoothstep(far, far + 0.01, r));
        float thin = 1.0 - smoothstep(0.0, 0.15, abs(fract(turn + n * 0.37) - 0.5));
        c += vec3(0.8, 0.9, 1.0) * streak * thin * step(0.4, s) * at * 1.5;
    }
    return c;
}
