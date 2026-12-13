// Rainbow Wash - Flowing colour light
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    vec3 r = hsv(uv.x * 0.7 + uv.y * 0.3 - time * 0.12, 0.65, 1.0);
    return mix(c, 1.0 - (1.0 - c) * (1.0 - r * 0.55), 0.8);
}
