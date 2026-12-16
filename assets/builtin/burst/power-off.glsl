// Power Off - an old tube switches off and comes back
uniform float progress;
vec3 effect(vec2 uv) {
    float p = clamp(progress, 0.0, 1.0);
    // Down to a line, the line to a dot, dark, and open again.
    float tall = p < 0.3 ? 1.0 - p / 0.3 : smoothstep(0.66, 0.92, p);
    float wide = p < 0.3 ? 1.0 : p < 0.5 ? 1.0 - (p - 0.3) / 0.2 : smoothstep(0.55, 0.7, p);
    vec2 size = max(vec2(wide, tall), vec2(0.004));
    vec2 at = (uv - 0.5) / size + 0.5;
    float inside = step(abs(uv.x - 0.5), size.x * 0.5) * step(abs(uv.y - 0.5), size.y * 0.5);
    float glow = (1.0 - min(tall, 1.0)) * step(p, 0.5);
    return (cam(clamp(at, 0.0, 1.0)) + glow) * inside;
}
