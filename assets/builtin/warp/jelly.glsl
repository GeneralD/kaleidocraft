// Jelly - Wobbles like a jelly
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float t = time * 3.0;
    float squash = sin(t) * 0.06;
    q *= vec2(1.0 + squash, 1.0 - squash * 0.8);
    q += vec2(sin(q.y * 6.0 + t * 1.3), sin(q.x * 5.0 + t)) * 0.015;
    return cam(placed(q));
}
