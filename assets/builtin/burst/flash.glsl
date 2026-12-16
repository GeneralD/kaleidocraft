// Flash - Flashing: one white burst that dies away
uniform float progress;
vec3 effect(vec2 uv) {
    float light = smoothstep(0.0, 0.08, progress) * (1.0 - smoothstep(0.08, 0.9, progress));
    return mix(cam(uv), vec3(1.0), light);
}
