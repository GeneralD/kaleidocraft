// Nebula - Drifting through space
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float n1 = noise(q * 3.0 + vec2(time * 0.05, 0.0));
    float n2 = noise(q * 6.0 - vec2(0.0, time * 0.07) + n1 * 2.0);
    vec3 cloud = mix(vec3(0.3, 0.05, 0.5), vec3(0.05, 0.4, 0.7), n1 * 0.6 + n2 * 0.4);
    cloud = mix(cloud, vec3(1.0, 0.4, 0.6), smoothstep(0.6, 0.9, n2));
    vec2 star = floor(uv * uImageSize / 2.0);
    float twinkle = step(0.996, hash(star)) * (0.5 + 0.5 * sin(time * 3.0 + hash(star + 1.0) * 6.28));
    vec3 c = cam(uv);
    return 1.0 - (1.0 - c) * (1.0 - cloud * 0.55) + twinkle;
}
