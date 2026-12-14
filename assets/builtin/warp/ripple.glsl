// Ripple - Rings on water
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float r = length(q);
    float w = sin(r * 48.0 - time * 6.0) * 0.012 * (1.0 - smoothstep(0.0, 0.8, r));
    return cam(placed(q + normalize(q + 0.0001) * w)) * (1.0 + w * 8.0);
}
