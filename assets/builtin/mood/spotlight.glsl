// Spotlight - A moving stage light
vec3 effect(vec2 uv) {
    vec2 at = vec2(sin(time * 0.7) * 0.18, sin(time * 1.1) * 0.08);
    float d = length(centred(uv) - at);
    float lit = 1.0 - smoothstep(0.28, 0.45, d);
    return cam(uv) * mix(vec3(0.12, 0.12, 0.18), vec3(1.15, 1.1, 0.98), lit);
}
