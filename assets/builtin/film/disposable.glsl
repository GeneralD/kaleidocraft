// Disposable - Flash photo with grain
vec3 effect(vec2 uv) {
    float flash = 1.0 - length(centred(uv)) * 0.7;
    vec3 c = cam(uv) * (0.82 + 0.45 * max(flash, 0.0));
    c = c * vec3(1.02, 1.05, 0.93) + vec3(0.02, 0.03, 0.05);
    return c + (hash(uv * uImageSize + floor(time * 12.0)) - 0.5) * 0.12;
}
