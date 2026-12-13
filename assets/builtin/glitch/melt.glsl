// Meltdown - The picture drips away
vec3 effect(vec2 uv) {
    float col = floor(uv.x * 80.0);
    float wait = noise(vec2(col * 0.25, 3.0));
    float phase = fract(time * 0.18);
    float fall = max(0.0, sin(phase * 3.14159) * 1.3 - wait) * 0.6;
    return cam(vec2(uv.x, min(uv.y + fall, 0.999)));
}
