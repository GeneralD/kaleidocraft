// Watercolor - Wet paint on paper
vec3 effect(vec2 uv) {
    vec2 wobble = vec2(noise(uv * 24.0), noise(uv * 24.0 + 7.0)) - 0.5;
    vec2 at = uv + wobble * 0.012;
    vec2 p = vec2(uImageSize.y / 160.0) / uImageSize;
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 12; i++) {
        float a = float(i) * 2.39996;
        sum += cam(at + vec2(cos(a), sin(a)) * p * sqrt(float(i) / 12.0));
    }
    vec3 c = floor(sum / 12.0 * 7.0 + 0.5) / 7.0;
    c = mix(c, vec3(1.0), 0.18) * (1.0 - edge(at, 2.0) * 0.6);
    return c * (0.9 + 0.14 * noise(uv * uImageSize / 4.0));
}
