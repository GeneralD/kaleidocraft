// Interference - Rings of colour wash over
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    vec2 a = vec2(sin(time * 0.3), cos(time * 0.4)) * 0.4;
    float w = sin(length(q - a) * 40.0 - time * 3.0) + sin(length(q + a.yx) * 40.0 - time * 2.5);
    vec3 c = cam(uv + vec2(w) * 0.002);
    return mix(c, c * hsv(w * 0.1 + time * 0.05, 0.5, 1.0) * 1.2, 0.2 + 0.08 * w);
}
