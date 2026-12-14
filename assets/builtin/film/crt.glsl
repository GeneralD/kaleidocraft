// CRT - Curved tube screen
vec3 effect(vec2 uv) {
    vec2 q = uv * 2.0 - 1.0;
    q *= 1.0 + vec2(q.y * q.y, q.x * q.x) * 0.06;
    vec2 at = q * 0.5 + 0.5;
    if (at.x < 0.0 || at.x > 1.0 || at.y < 0.0 || at.y > 1.0) return vec3(0.0);
    vec3 c = cam(at);
    float col = mod(floor(uv.x * uImageSize.x / 2.0), 3.0);
    c *= col < 0.5 ? vec3(1.2, 0.85, 0.85) : (col < 1.5 ? vec3(0.85, 1.2, 0.85) : vec3(0.85, 0.85, 1.2));
    c *= 0.82 + 0.18 * sin(at.y * 900.0 + time * 6.0);
    return c * 1.15 * (1.0 - smoothstep(0.6, 1.55, length(q)));
}
