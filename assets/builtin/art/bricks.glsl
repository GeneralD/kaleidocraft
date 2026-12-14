// Bricks - Built from toy bricks
vec3 effect(vec2 uv) {
    float cell = uImageSize.y / 40.0;
    vec2 p = uv * uImageSize / cell;
    vec2 f = fract(p) - 0.5;
    vec3 c = floor(cam((floor(p) + 0.5) * cell / uImageSize) * 6.0 + 0.5) / 6.0;
    float stud = length(f);
    float top = 1.0 - smoothstep(0.28, 0.32, stud);
    // Light from the top left.
    float shade = 1.0 + top * 0.35 * (f.y - f.x);
    shade -= (1.0 - smoothstep(0.0, 0.02, abs(stud - 0.3))) * 0.25;
    shade -= smoothstep(0.46, 0.5, max(abs(f.x), abs(f.y))) * 0.3;
    return c * shade;
}
