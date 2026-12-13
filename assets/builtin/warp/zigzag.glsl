// Zigzag - Sawtooth slices
vec3 effect(vec2 uv) {
    float saw = abs(fract(uv.y * 9.0 + time * 0.6) - 0.5) - 0.25;
    return cam(uv + vec2(saw * 0.07, 0.0));
}
