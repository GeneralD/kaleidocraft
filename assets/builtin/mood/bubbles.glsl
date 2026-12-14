// Bubbles - Rising soap bubbles
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float aspect = uImageSize.x / uImageSize.y;
    for (int i = 0; i < 16; i++) {
        float n = float(i);
        float r = 0.025 + 0.045 * hash(vec2(n, 1.0));
        vec2 at = vec2(hash(vec2(n, 2.0)) * aspect + sin(time + n) * 0.03, fract(hash(vec2(n, 3.0)) + time * (0.04 + 0.06 * hash(vec2(n, 4.0)))) * 1.3 - 0.15);
        vec2 d = vec2(uv.x * aspect, uv.y) - at;
        float k = length(d) / r;
        if (k < 1.0) {
            vec3 film = hsv(k * 0.8 + n * 0.13 + atan(d.y, d.x) * 0.15, 0.55, 1.0);
            c = mix(c, film, pow(k, 4.0) * 0.6) + vec3((1.0 - smoothstep(0.0, 0.3, distance(d / r, vec2(-0.4, 0.4))))) * 0.7;
        }
    }
    return c;
}
