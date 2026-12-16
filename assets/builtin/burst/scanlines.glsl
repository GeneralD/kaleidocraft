// Scanlines - heavy scan lines and a bright band sweep the screen
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = smoothstep(0.0, 0.15, progress) * (1.0 - smoothstep(0.8, 1.0, progress));
    float band = 1.0 - smoothstep(0.0, 0.09, abs(uv.y - fract(1.0 - time * 0.9)));
    vec3 c = cam(vec2(uv.x + band * 0.03 * strength, uv.y));
    float line = 0.5 + 0.5 * sin(uv.y * 620.0);
    vec3 screen = c * (0.45 + 0.75 * line) * vec3(0.9, 1.08, 0.95) + band * 0.25;
    return mix(c, screen, strength);
}
