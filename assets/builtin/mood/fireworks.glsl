// Fireworks - Bursts of light above
vec3 effect(vec2 uv) {
    float wide = uImageSize.x / uImageSize.y;
    vec2 q = uv * vec2(wide, 1.0);
    vec3 c = cam(uv) * 0.85;
    for (int b = 0; b < 3; b++) {
        float n = float(b);
        float t = time * 0.45 + n * 0.33;
        float k = floor(t);
        float age = fract(t);
        vec2 middle = vec2((0.2 + 0.6 * hash(vec2(k, n))) * wide, 0.55 + 0.35 * hash(vec2(n, k)));
        vec3 colour = hsv(hash(vec2(k + n, 3.0)), 0.7, 1.0);
        float fade = (1.0 - age) * (1.0 - age);
        for (int i = 0; i < 16; i++) {
            float a = float(i) * 0.3927 + hash(vec2(k, n)) * 6.28;
            vec2 spark = middle + vec2(cos(a), sin(a)) * age * 0.22 * (0.8 + 0.4 * hash(vec2(float(i), k))) - vec2(0.0, age * age * 0.08);
            float d = length(q - spark);
            c += colour * fade * ((1.0 - smoothstep(0.0, 0.012, d)) * 1.5 + (1.0 - smoothstep(0.0, 0.05, d)) * 0.15);
        }
    }
    return c;
}
