// Oil Paint - Thick brush patches
vec3 effect(vec2 uv) {
    vec2 p = vec2(uImageSize.y / 360.0) / uImageSize * 1.5;
    vec3 best = cam(uv);
    float least = 1000.0;
    for (int q = 0; q < 4; q++) {
        vec2 dir = vec2(q == 0 || q == 2 ? -1.0 : 1.0, q < 2 ? -1.0 : 1.0);
        vec3 sum = vec3(0.0), squares = vec3(0.0);
        for (int y = 0; y < 4; y++) {
            for (int x = 0; x < 4; x++) {
                vec3 s = cam(uv + vec2(x, y) * dir * p);
                sum += s;
                squares += s * s;
            }
        }
        vec3 mean = sum / 16.0;
        float spread = luma(abs(squares / 16.0 - mean * mean));
        if (spread < least) {
            least = spread;
            best = mean;
        }
    }
    return best;
}
