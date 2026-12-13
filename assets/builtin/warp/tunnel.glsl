// Endless Tunnel - The picture repeats inwards
vec3 effect(vec2 uv) {
    vec2 q = uv - 0.5;
    float m = max(abs(q.x), abs(q.y));
    float k = fract(log(m * 2.0 + 0.0001) / log(0.62) + time * 0.4);
    float zoom = pow(0.62, k) * 0.5 / max(m, 0.0001);
    return cam(q * zoom * 0.99 + 0.5) * (0.45 + 0.55 * smoothstep(0.0, 0.25, m));
}
