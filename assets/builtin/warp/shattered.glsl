// Shattered - Seen through broken glass
vec3 effect(vec2 uv) {
    vec2 q = centred(uv) * 5.0;
    vec2 i = floor(q);
    vec2 f = fract(q);
    float near = 8.0;
    float next = 8.0;
    vec2 shard = vec2(0.0);
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            vec2 g = vec2(float(x), float(y));
            float d = length(g + vec2(hash(i + g), hash(i + g + 31.0)) - f);
            next = d < near ? near : min(next, d);
            shard = d < near ? i + g : shard;
            near = min(near, d);
        }
    }
    vec2 shift = (vec2(hash(shard + 7.0), hash(shard + 13.0)) - 0.5) * 0.03;
    vec3 c = cam(uv + shift) * (0.9 + 0.2 * hash(shard + 3.0));
    return mix(c, vec3(0.95), (1.0 - smoothstep(0.0, 0.06, next - near)) * 0.7);
}
