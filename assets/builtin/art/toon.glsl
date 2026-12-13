// Toon Soft - Smooth cartoon shading
vec3 effect(vec2 uv) {
    vec2 p = vec2(uImageSize.y / 360.0) / uImageSize;
    vec3 c = cam(uv), sum = c;
    float total = 1.0;
    for (int i = 0; i < 20; i++) {
        float a = float(i) * 2.39996;
        vec3 s = cam(uv + vec2(cos(a), sin(a)) * p * 6.0 * sqrt(float(i + 1) / 20.0));
        float w = exp(-dot(s - c, s - c) * 30.0);
        sum += s * w;
        total += w;
    }
    vec3 smooth_ = sum / total;
    float l = luma(smooth_);
    smooth_ *= (floor(l * 5.0 + 0.5) / 5.0 + 0.04) / max(l, 0.04);
    return smooth_ * (1.0 - smoothstep(0.14, 0.3, edge(uv, uImageSize.y / 480.0)));
}
