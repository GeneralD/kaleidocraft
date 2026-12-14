// Hologram - Flashing: flickering blue projection
vec3 effect(vec2 uv) {
    float wob = sin(uv.y * 30.0 + time * 5.0) * 0.002 + step(0.97, noise(vec2(time * 8.0, uv.y * 12.0))) * 0.02;
    vec2 at = uv + vec2(wob, 0.0);
    float l = luma(cam(at));
    float lines = 0.7 + 0.3 * sin(uv.y * 520.0 - time * 18.0);
    float sweep = 1.0 - smoothstep(0.0, 0.08, abs(uv.y - fract(time * 0.25)));
    vec3 c = vec3(0.15, 0.75, 1.0) * (l * 1.1 + edge(at, 2.0) * 1.6) * lines;
    return c * (0.85 + 0.15 * sin(time * 40.0)) + sweep * vec3(0.1, 0.3, 0.4);
}
