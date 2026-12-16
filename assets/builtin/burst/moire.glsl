// Moire - rippling interference like a filmed screen
uniform float progress;
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float a = sin(length(q - vec2(0.18 * sin(time * 2.0), 0.0)) * 260.0);
    float b = sin(length(q + vec2(0.18 * cos(time * 1.6), 0.08)) * 262.0);
    float ripple = a * b;
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    vec3 c = cam(uv + vec2(ripple * 0.004 * strength));
    vec3 tint = hsv(fract(ripple * 0.35 + time * 0.2), 0.8, 1.0);
    return mix(c, c * (0.55 + 0.75 * tint), strength * abs(ripple));
}
