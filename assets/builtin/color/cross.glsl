// Cross Process - Wrong chemicals, nice result
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return vec3(smoothstep(0.0, 1.0, c.r), mix(c.g, smoothstep(0.0, 1.0, c.g), 0.7), c.b * 0.7 + 0.14);
}
