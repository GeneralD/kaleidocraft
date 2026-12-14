// Expired Film - Washed-out colours and stains
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    c = mix(c, vec3(luma(c)), 0.25);
    c = c * vec3(0.95, 1.0, 0.85) + vec3(0.06, 0.02, 0.08) * (1.0 - c);
    float blot = smoothstep(0.62, 0.8, noise(uv * 3.0 + 7.0));
    c = mix(c, c * vec3(1.2, 0.75, 0.6) + 0.1, blot * 0.6);
    c += vec3(1.0, 0.4, 0.1) * (1.0 - smoothstep(0.0, 0.35, uv.x)) * 0.25 * noise(vec2(uv.y * 4.0, 3.0));
    return c + (hash(uv * uImageSize) - 0.5) * 0.05;
}
