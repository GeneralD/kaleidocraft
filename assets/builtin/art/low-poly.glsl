// Low Poly - Made of flat triangles
vec3 effect(vec2 uv) {
    float cell = uImageSize.y / 28.0;
    vec2 p = uv * uImageSize / cell;
    vec2 id = floor(p);
    vec2 f = fract(p);
    float flip = step(0.5, hash(id));
    vec2 g = mix(f, vec2(1.0 - f.x, f.y), flip);
    float upper = step(g.x, g.y);
    vec2 middle = mix(vec2(2.0, 1.0), vec2(1.0, 2.0), upper) / 3.0;
    middle.x = mix(middle.x, 1.0 - middle.x, flip);
    return cam((id + middle) * cell / uImageSize) * (0.94 + 0.12 * hash(id + upper * 0.5));
}
