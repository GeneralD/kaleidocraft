// VHS - Worn video tape
vec3 effect(vec2 uv) {
    float wob = (noise(vec2(uv.y * 40.0, time * 9.0)) - 0.5) * 0.006;
    float band = 1.0 - smoothstep(0.0, 0.08, abs(fract(uv.y - time * 0.13) - 0.5));
    vec2 at = uv + vec2(wob + band * 0.012 * (hash(vec2(floor(uv.y * 240.0), floor(time * 30.0))) - 0.5), 0.0);
    vec3 c = vec3(cam(at + vec2(0.006, 0.0)).r, cam(at).g, cam(at - vec2(0.006, 0.0)).b);
    c = mix(vec3(luma(c)), c, 0.75) * 0.9 + 0.06;
    c += (hash(uv * uImageSize + fract(time) * 91.0) - 0.5) * (0.1 + band * 0.3);
    return c * (0.93 + 0.07 * sin(uv.y * 700.0));
}
