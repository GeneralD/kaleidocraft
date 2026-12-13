// Warp Speed - Rushing towards the middle
vec3 effect(vec2 uv) {
    vec2 d = uv - 0.5;
    float k = smoothstep(0.05, 0.6, length(d)) * 0.22;
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 24; i++) sum += cam(0.5 + d * (1.0 - k * float(i) / 24.0));
    return sum / 24.0;
}
