// Film Grain - Fine moving grain
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float n = hash(floor(uv * uImageSize / 1.5) + floor(time * 24.0) * 13.1) - 0.5;
    return c + n * 0.22 * (1.0 - abs(luma(c) - 0.5));
}
