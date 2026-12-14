// Phosphor - Green terminal screen
vec3 effect(vec2 uv) {
    vec2 d = uv - 0.5;
    vec2 at = uv + d * dot(d, d) * 0.18;
    float inside = step(0.0, at.x) * step(at.x, 1.0) * step(0.0, at.y) * step(at.y, 1.0);
    vec2 p = 3.0 / uImageSize;
    float l = luma(cam(at));
    float glow = (luma(cam(at + vec2(p.x, 0.0))) + luma(cam(at - vec2(p.x, 0.0))) + luma(cam(at + vec2(0.0, p.y))) + luma(cam(at - vec2(0.0, p.y)))) * 0.25;
    float scan = 0.65 + 0.35 * sin(at.y * uImageSize.y * 1.4);
    float band = 1.0 + 0.08 * (1.0 - smoothstep(0.0, 0.06, abs(fract(at.y - time * 0.09) - 0.5)));
    float rim = smoothstep(0.0, 0.03, min(min(at.x, 1.0 - at.x), min(at.y, 1.0 - at.y)));
    return vec3(0.25, 1.0, 0.45) * (l * scan + glow * 0.35) * band * rim * inside;
}
