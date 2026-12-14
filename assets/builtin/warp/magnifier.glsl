// Magnifier - A lens drifts around
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    vec2 m = vec2(sin(time * 0.5) * 0.35, cos(time * 0.37) * 0.2);
    float r = 0.22;
    float d = length(q - m);
    float inside = 1.0 - smoothstep(r - 0.005, r, d);
    vec3 c = mix(cam(uv), cam(placed(m + (q - m) * 0.55)) * 1.05, inside);
    c *= 1.0 - 0.25 * (1.0 - smoothstep(r, r + 0.05, d)) * (1.0 - inside);
    return mix(c, vec3(0.15), (1.0 - smoothstep(0.0, 0.012, abs(d - r))) * 0.8);
}
