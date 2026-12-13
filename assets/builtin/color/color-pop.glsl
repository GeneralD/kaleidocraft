// Color Pop - Only red stays in colour
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float red = smoothstep(0.1, 0.3, c.r - max(c.g, c.b));
    return mix(vec3(luma(c)), c, red);
}
