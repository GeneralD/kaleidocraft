// Spin Blur - Whirling edges
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float k = smoothstep(0.1, 0.7, length(q)) * 0.3;
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 24; i++) {
        float a = (float(i) / 23.0 - 0.5) * k;
        sum += cam(placed(mat2(cos(a), sin(a), -sin(a), cos(a)) * q));
    }
    return sum / 24.0;
}
