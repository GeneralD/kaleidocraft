// Kaleido Star - Turning mirrors
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float r = length(q);
    float seg = 6.2831853 / 12.0;
    float a = abs(mod(atan(q.y, q.x) + time * 0.25, seg * 2.0) - seg);
    vec2 at = placed(vec2(cos(a), sin(a)) * r);
    return cam(1.0 - abs(1.0 - mod(at, 2.0)));
}
