// Halftone - Newspaper dots
vec3 effect(vec2 uv) {
    float cell = uImageSize.y / 90.0;
    vec2 p = uv * uImageSize;
    p = mat2(0.707, 0.707, -0.707, 0.707) * p;
    vec2 mid = (floor(p / cell) + 0.5) * cell;
    vec2 at = mat2(0.707, -0.707, 0.707, 0.707) * mid / uImageSize;
    float l = luma(cam(at));
    float dot_ = 1.0 - smoothstep(-1.0, 1.0, length(p - mid) - cell * 0.72 * sqrt(1.0 - l));
    return mix(vec3(0.96, 0.93, 0.85), vec3(0.08, 0.07, 0.1), dot_);
}
