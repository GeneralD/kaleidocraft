// Frosted Glass - Behind textured glass
vec3 effect(vec2 uv) {
    vec2 g = uv * vec2(uImageSize.x / uImageSize.y, 1.0) * 55.0;
    vec2 d = vec2(noise(g), noise(g + 31.0)) - 0.5;
    return cam(uv + d * 0.035);
}
