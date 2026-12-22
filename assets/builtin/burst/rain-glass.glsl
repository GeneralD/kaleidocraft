// Rain Glass - the picture bends behind water running down a window
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    float streams = noise(vec2(uv.x * 34.0, uv.y * 5.0 - time * 1.4));
    float threads = noise(vec2(uv.x * 90.0, uv.y * 12.0 - time * 4.0));
    vec2 offset = vec2((streams - 0.5) * 0.025, (threads - 0.5) * 0.012) * strength;
    vec3 bent = cam(clamp(uv + offset, 0.0, 1.0));
    float glint = smoothstep(0.62, 0.95, streams) * 0.16 * strength;
    return mix(cam(uv), bent + glint * vec3(0.7, 0.85, 1.0), strength);
}
