// Bulge - Big middle
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float r = length(q);
    return cam(placed(q * mix(0.45, 1.0, smoothstep(0.0, 0.45, r))));
}
