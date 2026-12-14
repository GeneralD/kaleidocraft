// Infrared - Pale glowing skin and white leaves
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = smoothstep(0.1, 1.0, clamp(c.r * 0.75 + c.g * 0.55 - c.b * 0.35, 0.0, 1.0));
    vec2 p = 4.0 / uImageSize;
    float around = 0.0;
    for (int i = 0; i < 4; i++) {
        float a = float(i) * 1.5708;
        vec3 s = cam(uv + vec2(cos(a), sin(a)) * p * 3.0);
        around += smoothstep(0.1, 1.0, clamp(s.r * 0.75 + s.g * 0.55 - s.b * 0.35, 0.0, 1.0));
    }
    return vec3(max(l, around * 0.25 * 0.85) * 0.92) * vec3(1.0, 0.97, 0.94);
}
