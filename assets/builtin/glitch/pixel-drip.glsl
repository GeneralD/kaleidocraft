// Pixel Drip - Bright areas melt downwards
vec3 effect(vec2 uv) {
    float col = floor(uv.x * uImageSize.x / 4.0);
    float len = 0.04 + 0.16 * hash(vec2(col, 1.0)) * (0.6 + 0.4 * sin(time + col));
    vec3 c = cam(uv);
    for (int i = 1; i <= 16; i++) {
        vec3 above = cam(uv + vec2(0.0, len * float(i) / 16.0));
        if (luma(above) > 0.62 && luma(above) > luma(c)) c = mix(above, c, float(i) / 24.0);
    }
    return c;
}
