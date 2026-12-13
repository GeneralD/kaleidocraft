// Nine Screens - A wall of copies
vec3 effect(vec2 uv) {
    vec2 g = floor(uv * 3.0);
    vec3 c = cam(fract(uv * 3.0));
    float t = mod(g.x + g.y * 3.0, 3.0);
    return t < 0.5 ? c : (t < 1.5 ? c.gbr : c.brg);
}
