// God Rays - Beams of light from above
vec3 effect(vec2 uv) {
    vec2 from = vec2(0.5, 1.15);
    vec3 glow = vec3(0.0);
    for (int i = 1; i <= 32; i++) {
        vec2 at = mix(uv, from, float(i) / 40.0);
        glow += max(cam(clamp(at, 0.0, 1.0)) - 0.55, 0.0);
    }
    vec2 d = centred(uv) - centred(from);
    float beams = noise(vec2(atan(d.x, -d.y) * 14.0, time * 0.4));
    return cam(uv) + glow / 32.0 * 1.6 + vec3(1.0, 0.9, 0.65) * beams * beams * 0.28 * smoothstep(0.0, 1.0, uv.y);
}
