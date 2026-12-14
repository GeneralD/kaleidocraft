// Sakura - Cherry petals falling
vec3 effect(vec2 uv) {
    vec3 c = cam(uv) * vec3(1.03, 0.98, 1.0) + vec3(0.03, 0.0, 0.02);
    vec2 q = uv * vec2(uImageSize.x / uImageSize.y, 1.0);
    for (int i = 1; i <= 3; i++) {
        float n = float(i);
        vec2 p = q * (5.0 + n * 3.0) + vec2(sin(time * 0.8 + n) * 0.6 + time * 0.3, time * (0.6 + n * 0.25));
        vec2 id = floor(p);
        vec2 at = fract(p) - (vec2(hash(id + n), hash(id + n + 9.0)) * 0.5 + 0.25);
        float a = time * (1.0 + hash(id)) * 2.0 + hash(id + 4.0) * 6.28;
        at = mat2(cos(a), sin(a), -sin(a), cos(a)) * at;
        float petal = (1.0 - smoothstep(0.1, 0.14, length(at * vec2(1.0, 2.2)))) * step(0.55, hash(id + n * 3.0));
        c = mix(c, vec3(1.0, 0.75, 0.82) * (0.85 + 0.3 * at.x / 0.14), petal * 0.9);
    }
    return c;
}
