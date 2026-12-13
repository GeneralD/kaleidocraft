// Vivid - Punchy colours
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return (mix(vec3(l), c, 1.55) - 0.5) * 1.08 + 0.5;
}
