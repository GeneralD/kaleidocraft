// Broken Sensor - Stuck pixels and banding
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    vec2 g = floor(uv * uImageSize / 3.0);
    float h = hash(g);
    if (h > 0.996) return vec3(step(0.5, hash(g + 1.0)), step(0.5, hash(g + 2.0)), step(0.5, hash(g + 3.0)));
    float column = step(0.985, hash(vec2(floor(uv.x * 160.0), floor(time * 2.0))));
    return mix(c, c.gbr * 1.2, column);
}
