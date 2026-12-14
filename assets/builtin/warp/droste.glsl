// Droste - A picture inside the picture, for ever
vec3 effect(vec2 uv) {
    float s = 0.42;
    vec2 half_ = vec2(uImageSize.x / uImageSize.y * 0.5, 0.5);
    float zoom = pow(s, fract(time * 0.2));
    vec2 q = centred(uv) * zoom;
    float m = max(max(abs(q.x) / half_.x, abs(q.y) / half_.y), 0.0001);
    float scale = pow(s, floor(log(m) / log(s)));
    float frame = smoothstep(0.95, 0.97, m / scale);
    return mix(cam(placed(q / scale)), vec3(0.96), frame);
}
