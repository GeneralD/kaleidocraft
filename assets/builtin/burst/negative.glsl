// Negative - Flashing: the colours turn inside out twice
uniform float progress;
vec3 effect(vec2 uv) {
    // Two inversions in a second: within three flashes a second.
    float on = step(0.05, progress) * step(progress, 0.35) + step(0.6, progress) * step(progress, 0.9);
    vec3 c = cam(uv);
    return mix(c, 1.0 - c, on);
}
