// Light Leak - Drifting orange flare
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    vec2 a = vec2(0.05 + 0.1 * sin(time * 0.6), 0.7 + 0.2 * cos(time * 0.4));
    vec2 b = vec2(0.95 + 0.08 * cos(time * 0.5), 0.2 + 0.2 * sin(time * 0.7));
    vec3 leak = vec3(1.0, 0.45, 0.1) * (1.0 - smoothstep(0.0, 0.65, distance(uv, a))) + vec3(1.0, 0.2, 0.4) * (1.0 - smoothstep(0.0, 0.5, distance(uv, b)));
    return 1.0 - (1.0 - c) * (1.0 - leak * 0.75);
}
