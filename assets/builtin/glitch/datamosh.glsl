// Smear - Blocks drag their colours
vec3 effect(vec2 uv) {
    vec2 cells = vec2(uImageSize.x / uImageSize.y, 1.0) * 18.0;
    vec2 cell = floor(uv * cells);
    float t = floor(time * 3.0);
    float hit = step(0.7, hash(cell + t));
    vec2 dir = vec2(hash(cell + t + 1.0) - 0.5, hash(cell + t + 2.0) - 0.5);
    vec2 at = mix(uv, (cell + fract(uv * cells) * 0.15) / cells + dir * 0.05, hit);
    vec3 c = cam(at);
    return mix(c, vec3(c.g, c.b, c.r), hit * step(0.9, hash(cell + t + 5.0)));
}
