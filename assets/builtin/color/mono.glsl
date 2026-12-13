// Mono - Black and white
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return vec3(l);
}
