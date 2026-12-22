// Night Vision - the room goes green through a night scope
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    vec3 c = cam(uv);
    float grain = hash(floor(uv * uImageSize / 2.0) + floor(time * 12.0) * 13.0) - 0.5;
    float gain = pow(luma(c), 0.55) * 1.45 + grain * 0.06;
    vec3 scope = vec3(0.02, 0.08, 0.02) + vec3(0.1, 1.0, 0.25) * gain * 0.75;
    float centre = 1.0 - smoothstep(0.35, 0.85, length(centred(uv)));
    scope *= 0.45 + 0.55 * centre;
    return mix(c, scope, strength);
}
