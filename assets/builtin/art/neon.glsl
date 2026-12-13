// Neon - Glowing edges
vec3 effect(vec2 uv) {
    float e = edge(uv, uImageSize.y / 360.0);
    vec3 glow = hsv(uv.x * 0.6 + uv.y * 0.3 + time * 0.1, 0.85, 1.0);
    return cam(uv) * 0.18 + glow * smoothstep(0.05, 0.35, e) * 1.2;
}
