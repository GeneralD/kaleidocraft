// Aurora - Northern lights overhead
vec3 effect(vec2 uv) {
    vec3 c = cam(uv) * vec3(0.85, 0.9, 1.05);
    vec3 light = vec3(0.0);
    for (int i = 0; i < 3; i++) {
        float n = float(i);
        float y = 0.78 + n * 0.06 + (noise(vec2(uv.x * 3.0 + time * 0.25 + n * 7.0, n)) - 0.5) * 0.3;
        float band = (1.0 - smoothstep(0.0, 0.16, uv.y - y)) * step(y, uv.y) + (1.0 - smoothstep(0.0, 0.04, y - uv.y)) * step(uv.y, y);
        float rays = 0.5 + 0.5 * noise(vec2(uv.x * 40.0 + time, n * 3.0));
        light += hsv(0.36 + n * 0.14, 0.75, 1.0) * band * rays * 0.45;
    }
    return 1.0 - (1.0 - c) * (1.0 - light);
}
