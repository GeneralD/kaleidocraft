// TV Static - Weak analogue channel
vec3 effect(vec2 uv) {
    float n = hash(floor(uv * uImageSize / 2.0) + floor(time * 30.0) * 3.7);
    float ghost = luma(cam(uv - vec2(0.025, 0.0)));
    float l = luma(cam(uv)) * 0.8 + ghost * 0.3;
    float bar = 1.0 - smoothstep(0.0, 0.12, abs(fract(uv.y + time * 0.35) - 0.5));
    return vec3(mix(l, n, 0.28 + bar * 0.3));
}
