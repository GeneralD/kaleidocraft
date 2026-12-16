// Lost Sync - the picture rolls because it lost its hold
uniform float progress;
vec3 effect(vec2 uv) {
    // Fast at first, then it settles back where it belongs after three turns.
    float turn = 1.0 - pow(1.0 - clamp(progress, 0.0, 1.0), 2.0);
    float y = fract(uv.y + turn * 3.0);
    float loose = 1.0 - progress;
    vec2 at = vec2(fract(uv.x + sin(y * 9.0 + time * 17.0) * 0.02 * loose), y);
    vec3 c = cam(at);
    float bar = 1.0 - smoothstep(0.0, 0.06, min(y, 1.0 - y));
    return c * (1.0 - 0.85 * bar * step(progress, 0.97));
}
