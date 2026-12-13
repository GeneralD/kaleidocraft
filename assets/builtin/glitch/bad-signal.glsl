// Bad Signal - Flashing: the picture rolls and tears
vec3 effect(vec2 uv) {
    float burst = step(0.7, noise(vec2(time * 1.6, 4.0)));
    vec2 at = vec2(uv.x + sin(uv.y * 18.0 + time * 14.0) * 0.012 * burst, fract(uv.y + burst * time * 0.6));
    vec3 c = cam(at);
    float snow = hash(uv * uImageSize + fract(time) * 57.0);
    return mix(c, vec3(snow), 0.06 + 0.35 * burst * step(0.6, noise(vec2(uv.y * 25.0, time * 20.0))));
}
