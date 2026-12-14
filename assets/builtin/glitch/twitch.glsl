// Twitch - A jolt every few seconds
vec3 effect(vec2 uv) {
    float k = floor(time / 2.5);
    float on = step(fract(time / 2.5) * 2.5, 0.18) * step(0.4, hash(vec2(k, 1.0)));
    float amount = on * (0.01 + 0.03 * hash(vec2(k, floor(time * 30.0))));
    vec2 at = uv + vec2(amount * sign(sin(uv.y * 40.0 + k)), 0.0);
    vec3 c = vec3(cam(at + vec2(amount, 0.0)).r, cam(at).g, cam(at - vec2(amount, 0.0)).b);
    return c + max(c - 0.6, 0.0) * 0.6;
}
