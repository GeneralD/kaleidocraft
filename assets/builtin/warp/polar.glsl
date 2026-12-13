// Polar - Bent into a ring
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float a = atan(q.x, q.y) / 6.2831853 + 0.5;
    return cam(vec2(abs(fract(a) * 2.0 - 1.0), clamp(length(q) * 1.6, 0.0, 1.0)));
}
