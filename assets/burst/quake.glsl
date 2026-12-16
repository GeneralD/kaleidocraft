// Quake - the whole picture shakes
uniform float progress;
vec3 effect(vec2 uv) {
    float force = sin(3.14159 * clamp(progress, 0.0, 1.0));
    vec2 jolt = vec2(noise(vec2(time * 24.0, 1.0)) - 0.5, noise(vec2(time * 27.0, 9.0)) - 0.5) * 0.12 * force;
    vec2 at = (uv - 0.5) * (1.0 - 0.14 * force) + 0.5 + jolt;
    return cam(clamp(at, 0.0, 1.0));
}
