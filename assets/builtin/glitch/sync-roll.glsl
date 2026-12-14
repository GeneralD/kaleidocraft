// Sync Roll - The picture rolls and slips
vec3 effect(vec2 uv) {
    float y = fract(uv.y + 0.25 * (time + 0.6 * sin(time)));
    vec2 at = vec2(uv.x + (noise(vec2(uv.y * 30.0, time * 5.0)) - 0.5) * 0.01, y);
    float bar = smoothstep(0.0, 0.03, y) * (1.0 - smoothstep(0.97, 1.0, y));
    return cam(at) * bar + (hash(uv * uImageSize + fract(time) * 37.0) - 0.5) * 0.06;
}
