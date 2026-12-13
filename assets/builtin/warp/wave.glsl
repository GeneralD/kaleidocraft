// Wave - Wobbly picture
vec3 effect(vec2 uv) {
    return cam(uv + vec2(sin(uv.y * 22.0 + time * 3.0), cos(uv.x * 18.0 + time * 2.4)) * 0.012);
}
