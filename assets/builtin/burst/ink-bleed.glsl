// Ink Bleed - dark ink blooms through the picture and dries away
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    float grain = noise(uv * 6.0 + vec2(3.0, 1.0)) * 0.32 + noise(uv * 18.0) * 0.12;
    float radius = length(centred(uv)) + grain;
    float depth = strength * 1.25 - radius;
    float cover = smoothstep(0.0, 0.1, depth);
    vec3 c = cam(uv);
    vec3 ink = vec3(0.01, 0.018, 0.045) + c * 0.1;
    vec3 wet = mix(c, ink, cover);
    float rim = smoothstep(0.0, 0.04, depth) * (1.0 - smoothstep(0.04, 0.12, depth));
    wet += vec3(0.02, 0.06, 0.12) * rim * strength;
    return mix(c, wet, strength);
}
