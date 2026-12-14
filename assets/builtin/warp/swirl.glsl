// Swirl - Twisted middle
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float a = (1.0 - smoothstep(0.0, 0.55, length(q))) * 3.0 * sin(time * 0.7);
    return cam(placed(mat2(cos(a), sin(a), -sin(a), cos(a)) * q));
}
