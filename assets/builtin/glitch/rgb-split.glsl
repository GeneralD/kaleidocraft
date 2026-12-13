// RGB Split - Colours drift apart
vec3 effect(vec2 uv) {
    float a = time * 2.3;
    float amp = 0.008 + 0.012 * pow(abs(sin(time * 1.7)), 8.0);
    vec2 d = vec2(cos(a), sin(a * 0.7)) * amp;
    return vec3(cam(uv + d).r, cam(uv).g, cam(uv - d).b);
}
