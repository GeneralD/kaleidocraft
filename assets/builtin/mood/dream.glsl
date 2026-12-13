// Dream - Soft glow
vec3 effect(vec2 uv) {
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 24; i++) {
        float a = float(i) * 2.39996;
        sum += cam(uv + vec2(cos(a), sin(a)) * sqrt(float(i) / 24.0) * 0.018);
    }
    vec3 c = cam(uv), soft = sum / 24.0;
    return 1.0 - (1.0 - c) * (1.0 - soft * 0.55);
}
