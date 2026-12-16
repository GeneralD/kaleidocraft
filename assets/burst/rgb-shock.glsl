// RGB Shock - the colours are knocked apart and snap back
uniform float progress;
vec3 effect(vec2 uv) {
    float hit = pow(1.0 - clamp(progress, 0.0, 1.0), 2.0);
    vec2 push = vec2(0.07, 0.02) * hit * vec2(sin(time * 60.0), cos(time * 47.0));
    vec2 q = (uv - 0.5) * (1.0 - 0.08 * hit) + 0.5;
    return vec3(cam(q + push).r, cam(q).g, cam(q - push).b);
}
