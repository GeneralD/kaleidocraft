// Morning Fog - Drifting mist
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    vec2 q = uv * vec2(uImageSize.x / uImageSize.y, 1.0);
    float m = noise(q * 2.5 + vec2(time * 0.15, 0.0)) * 0.65 + noise(q * 6.0 - vec2(time * 0.25, 0.0)) * 0.35;
    return mix(c, vec3(0.85, 0.88, 0.92), m * (0.75 - uv.y * 0.45));
}
