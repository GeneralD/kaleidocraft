// Silent Movie - Flashing: flicker, dust and scratches
vec3 effect(vec2 uv) {
    float t = floor(time * 14.0);
    vec2 at = uv + vec2(0.0, (hash(vec2(t, 2.0)) - 0.5) * 0.008);
    float l = luma(cam(at)) * (0.86 + 0.2 * hash(vec2(t, 7.0)));
    float line = (1.0 - smoothstep(0.0, 0.0016, abs(uv.x - hash(vec2(t, 3.0))))) * step(0.4, hash(vec2(t, 4.0)));
    float dust = step(0.985, noise(uv * uImageSize / 6.0 + t * 37.0));
    vec3 c = vec3(l) * vec3(1.08, 0.98, 0.82) + line * 0.45 - dust * 0.6;
    return c * (1.0 - smoothstep(0.35, 0.9, length(uv - 0.5)));
}
