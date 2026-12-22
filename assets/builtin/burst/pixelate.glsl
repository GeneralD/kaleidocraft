// Pixelate - the picture falls apart into huge pixels and heals
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    vec2 cells = vec2(64.0, 36.0);
    vec2 block = (floor(uv * cells) + 0.5) / cells;
    vec3 coarse = cam(block);
    vec3 inked = floor(coarse * 4.0 + 0.5) / 4.0;
    return mix(cam(uv), mix(coarse, inked, 0.4), strength);
}
