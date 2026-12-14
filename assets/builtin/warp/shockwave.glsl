// Shockwave - A pulse spreads out
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float r = length(q);
    float front = fract(time * 0.55) * 1.3;
    float ring = 1.0 - smoothstep(0.0, 0.1, abs(r - front));
    vec2 push = q / max(r, 0.001) * sin((r - front) * 60.0) * ring * 0.035;
    return cam(placed(q - push)) * (1.0 + ring * 0.25);
}
