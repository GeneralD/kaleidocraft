// Cyanotype - Prussian blue sun print
vec3 effect(vec2 uv) {
    float l = smoothstep(0.08, 0.92, luma(cam(uv)));
    float paper = (noise(uv * uImageSize / 3.0) - 0.5) * 0.04;
    return mix(vec3(0.03, 0.13, 0.32), vec3(0.93, 0.95, 0.97), l) + paper;
}
