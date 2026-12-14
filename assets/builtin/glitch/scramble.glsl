// Scramble - Tiles swap places now and then
vec3 effect(vec2 uv) {
    vec2 grid = vec2(6.0, 4.0);
    vec2 id = floor(uv * grid);
    vec2 f = fract(uv * grid);
    float t = floor(time / 1.5);
    float moved = step(0.7, hash(id + t * 3.1));
    vec2 from = floor(vec2(hash(id + t), hash(id.yx + t + 5.0)) * grid);
    vec3 c = cam((mix(id, from, moved) + f) / grid);
    return mix(c, vec3(0.0), step(0.97, max(f.x, f.y)) * moved * 0.6);
}
