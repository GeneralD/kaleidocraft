// Shine - A glint sweeps across
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float p = uv.x + uv.y * 0.35 - fract(time * 0.35) * 2.6 + 0.4;
    return c + vec3(1.0, 0.97, 0.9) * ((1.0 - smoothstep(0.0, 0.13, abs(p))) * 0.35 + (1.0 - smoothstep(0.0, 0.02, abs(p - 0.2))) * 0.25);
}
