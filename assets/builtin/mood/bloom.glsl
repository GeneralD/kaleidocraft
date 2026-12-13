// Bloom - Bright parts glow
vec3 effect(vec2 uv) {
    vec3 glow = vec3(0.0);
    for (int i = 0; i < 40; i++) {
        float a = float(i) * 2.39996;
        vec3 s = cam(uv + vec2(cos(a), sin(a)) * sqrt(float(i) / 40.0) * 0.05);
        glow += max(s - 0.62, 0.0);
    }
    return cam(uv) + glow / 40.0 * 2.4;
}
