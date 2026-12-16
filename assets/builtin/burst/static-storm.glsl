// Static Storm - the signal drowns in snow
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = smoothstep(0.0, 0.1, progress) * (1.0 - smoothstep(0.8, 1.0, progress));
    float shake = (noise(vec2(uv.y * 80.0, time * 40.0)) - 0.5) * 0.05 * strength;
    vec3 c = cam(vec2(uv.x + shake, uv.y));
    float snow = hash(floor(uv * uImageSize / 2.0) + floor(time * 30.0) * 17.0);
    float band = 0.75 + 0.25 * noise(vec2(uv.y * 6.0 - time * 9.0, 2.0));
    return mix(c, vec3(snow * band), 0.93 * strength);
}
