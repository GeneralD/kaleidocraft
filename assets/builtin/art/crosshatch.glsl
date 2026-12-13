// Cross Hatch - Pen strokes
vec3 effect(vec2 uv) {
    vec2 p = uv * uImageSize * 720.0 / uImageSize.y;
    float l = luma(cam(uv));
    float ink = 0.0;
    if (l < 0.8 && mod(p.x + p.y, 9.0) < 1.6) ink = 1.0;
    if (l < 0.6 && mod(p.x - p.y, 9.0) < 1.6) ink = 1.0;
    if (l < 0.4 && mod(p.x + p.y + 4.5, 9.0) < 1.6) ink = 1.0;
    if (l < 0.2 && mod(p.x - p.y + 4.5, 9.0) < 1.6) ink = 1.0;
    ink = max(ink, smoothstep(0.1, 0.3, edge(uv, 1.5)));
    return mix(vec3(0.97, 0.95, 0.9), vec3(0.1, 0.1, 0.18), ink);
}
