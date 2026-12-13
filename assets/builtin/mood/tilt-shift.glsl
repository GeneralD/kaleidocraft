// Miniature - Toy town focus
vec3 effect(vec2 uv) {
    float blur = smoothstep(0.1, 0.45, abs(uv.y - 0.45)) * 0.016;
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 24; i++) {
        float a = float(i) * 2.39996;
        sum += cam(uv + vec2(cos(a), sin(a)) * sqrt(float(i) / 24.0) * blur);
    }
    vec3 c = sum / 24.0;
    return mix(vec3(luma(c)), c, 1.35);
}
