// Super 8 - Flashing: warm, flickering home movie
vec3 effect(vec2 uv) {
    float t = floor(time * 18.0);
    vec3 c = cam(uv + vec2(hash(vec2(t, 1.0)) - 0.5, hash(vec2(t, 5.0)) - 0.5) * 0.004);
    c = c * vec3(1.16, 1.0, 0.76) + (hash(uv * uImageSize + t) - 0.5) * 0.14;
    vec2 d = abs(uv - 0.5) * vec2(1.0, 1.08);
    float window = 1.0 - smoothstep(0.47, 0.5, max(d.x, d.y));
    return c * window * (0.9 + 0.1 * hash(vec2(t, 9.0)));
}
