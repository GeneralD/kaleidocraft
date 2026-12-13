// Thermal - Heat camera colours
vec3 effect(vec2 uv) {
    float l = luma(cam(uv));
    vec3 c = mix(vec3(0.05, 0.0, 0.4), vec3(0.8, 0.0, 0.6), smoothstep(0.0, 0.35, l));
    c = mix(c, vec3(1.0, 0.45, 0.0), smoothstep(0.35, 0.65, l));
    c = mix(c, vec3(1.0, 0.95, 0.2), smoothstep(0.65, 0.85, l));
    return mix(c, vec3(1.0), smoothstep(0.85, 1.0, l));
}
