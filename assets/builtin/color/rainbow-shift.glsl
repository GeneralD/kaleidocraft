// Hue Wheel - Colours turn over time
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float a = time * 0.8;
    vec3 k = vec3(0.57735);
    return c * cos(a) + cross(k, c) * sin(a) + k * dot(k, c) * (1.0 - cos(a));
}
