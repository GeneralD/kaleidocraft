// Funhouse - Fairground mirror
vec3 effect(vec2 uv) {
    vec2 q = uv - 0.5;
    q.x *= 1.0 + 0.3 * sin(uv.y * 9.0 + time * 1.5);
    q.y *= 1.0 + 0.12 * sin(uv.x * 7.0 - time);
    return cam(q + 0.5);
}
