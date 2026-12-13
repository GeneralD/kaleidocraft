// Little Planet - Rolled into a ball
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float r = length(q);
    float a = atan(q.x, -q.y) / 6.2831853 + time * 0.03;
    vec2 at = vec2(abs(fract(a * 2.0) * 2.0 - 1.0), clamp(r * 1.7, 0.0, 1.0));
    return cam(at);
}
