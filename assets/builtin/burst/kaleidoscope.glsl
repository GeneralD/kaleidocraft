// Kaleidoscope - six mirrored wedges spin the picture into lace
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    vec2 q = centred(uv);
    float radius = length(q);
    float sector = 6.28318 / 6.0;
    float angle = atan(q.y, q.x) + time * 0.45 * strength;
    angle = abs(mod(angle, sector) - sector * 0.5);
    vec2 folded = radius * vec2(cos(angle), sin(angle));
    vec3 mirrored = cam(clamp(placed(folded), 0.0, 1.0));
    vec3 vivid = mix(vec3(luma(mirrored)), mirrored * 1.15, 1.25);
    return mix(cam(uv), vivid, strength);
}
