// Honeycomb - Six sided tiles
vec3 effect(vec2 uv) {
    vec2 scale = vec2(uImageSize.x / uImageSize.y, 1.0) * 44.0;
    vec2 p = uv * scale;
    vec2 r = vec2(1.0, 1.732);
    vec2 a = mod(p, r) - r * 0.5;
    vec2 b = mod(p - r * 0.5, r) - r * 0.5;
    vec2 g = dot(a, a) < dot(b, b) ? a : b;
    vec3 c = cam((p - g) / scale);
    float rim = max(abs(g.x), dot(abs(g), vec2(0.5, 0.866)));
    return c * (1.0 - smoothstep(0.42, 0.5, rim));
}
