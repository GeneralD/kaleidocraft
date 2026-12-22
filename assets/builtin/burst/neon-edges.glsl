// Neon Edges - the scene falls away leaving glowing outlines
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    vec3 c = cam(uv);
    float outline = smoothstep(0.035, 0.22, edge(uv, 1.6));
    vec3 paint = hsv(fract(0.55 + 0.3 * luma(c) + time * 0.08), 0.95, 1.0);
    vec3 neon = vec3(0.005, 0.01, 0.02) + paint * outline * 1.25;
    return mix(c, neon, strength);
}
