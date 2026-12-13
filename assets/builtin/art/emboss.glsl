// Emboss - Pressed metal
vec3 effect(vec2 uv) {
    vec2 p = vec2(uImageSize.y / 360.0) / uImageSize;
    float d = luma(cam(uv + p)) - luma(cam(uv - p));
    return vec3(0.5 + d * 2.2) * vec3(0.95, 0.97, 1.05);
}
