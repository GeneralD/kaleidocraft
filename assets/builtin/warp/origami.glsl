// Origami - Folded like paper
vec3 effect(vec2 uv) {
    float x = uv.x * 4.0;
    float f = fract(x);
    float side = mod(floor(x), 2.0) < 0.5 ? 1.0 : -1.0;
    float depth = 0.25 + 0.1 * sin(time);
    vec2 at = vec2(uv.x, 0.5 + (uv.y - 0.5) * (1.0 - 0.08 * depth * side * (f - 0.5)));
    float shade = 1.0 + side * (f - 0.5) * depth * 1.4 - (1.0 - smoothstep(0.0, 0.02, min(f, 1.0 - f))) * 0.2;
    shade *= 1.0 - (1.0 - smoothstep(0.0, 0.012, abs(uv.y - 0.5))) * 0.15 + (uv.y > 0.5 ? 0.04 : -0.04);
    return cam(at) * shade;
}
