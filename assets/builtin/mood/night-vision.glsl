// Night Vision - Green scope
vec3 effect(vec2 uv) {
    float l = pow(luma(cam(uv)), 0.7) * 1.25;
    l += (hash(uv * uImageSize + floor(time * 30.0)) - 0.5) * 0.25;
    vec2 q = centred(uv);
    float scope = 1.0 - smoothstep(0.52, 0.62, length(q));
    return vec3(0.1, 1.0, 0.25) * l * scope * (0.9 + 0.1 * sin(uv.y * 600.0));
}
