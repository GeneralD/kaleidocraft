// Dissolve - the picture burns away grain by grain and returns
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    vec2 grain = floor(uv * uImageSize / 7.0);
    float order = hash(grain);
    float threshold = strength * 0.92;
    float gone = step(order, threshold);
    float near_edge = threshold - order;
    float embers = smoothstep(0.0, 0.04, near_edge) * (1.0 - smoothstep(0.04, 0.12, near_edge));
    vec3 c = cam(uv);
    vec3 burnt = mix(c, vec3(0.0), gone) + vec3(1.0, 0.32, 0.03) * embers * 0.45;
    return mix(c, burnt, strength);
}
