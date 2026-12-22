// Thermal - heat vision paints the room in false colour
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    vec3 c = cam(uv);
    float heat = pow(luma(c), 0.8);
    vec3 palette = vec3(0.02, 0.0, 0.08);
    palette = mix(palette, vec3(0.45, 0.0, 0.65), smoothstep(0.05, 0.35, heat));
    palette = mix(palette, vec3(1.0, 0.12, 0.03), smoothstep(0.32, 0.68, heat));
    palette = mix(palette, vec3(1.0, 0.92, 0.3), smoothstep(0.66, 0.94, heat));
    return mix(c, palette, strength);
}
