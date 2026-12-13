// Ghost Echo - Coloured after-images
vec3 effect(vec2 uv) {
    vec2 d = vec2(sin(time * 1.3), cos(time * 1.7)) * 0.035;
    vec3 a = cam(uv + d) * vec3(1.0, 0.2, 0.4);
    vec3 b = cam(uv - d) * vec3(0.2, 0.6, 1.0);
    return 1.0 - (1.0 - cam(uv) * 0.75) * (1.0 - a * 0.4) * (1.0 - b * 0.4);
}
