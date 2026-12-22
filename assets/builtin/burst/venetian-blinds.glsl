// Venetian Blinds - slats close over the picture and open again
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    float slats = 9.0;
    float row = floor(uv.y * slats);
    float local = fract(uv.y * slats);
    float open = max(1.0 - strength * 0.9, 0.08);
    float squeezed = (local - 0.5) / open + 0.5;
    vec2 at = vec2(uv.x, (row + clamp(squeezed, 0.0, 1.0)) / slats);
    float inside = 1.0 - step(0.5, abs(squeezed - 0.5));
    return mix(cam(uv), cam(at) * inside, strength);
}
