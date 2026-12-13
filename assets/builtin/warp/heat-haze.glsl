// Heat Haze - Shimmering hot air
vec3 effect(vec2 uv) {
    vec2 d = vec2(noise(vec2(uv.x * 30.0, uv.y * 18.0 - time * 5.0)), noise(vec2(uv.x * 26.0 + 9.0, uv.y * 20.0 - time * 4.0))) - 0.5;
    return cam(uv + d * 0.014 * (1.2 - uv.y)) * vec3(1.06, 1.0, 0.92);
}
