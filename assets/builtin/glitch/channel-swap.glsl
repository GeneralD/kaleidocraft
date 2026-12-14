// Channel Swap - Colours trade places
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float t = time / 3.0;
    float k = mod(floor(t), 3.0);
    // Never the colours as they are: that would look like nothing happening.
    vec3 now = k < 0.5 ? c.gbr : (k < 1.5 ? c.brg : c.bgr);
    vec3 next = k < 0.5 ? c.brg : (k < 1.5 ? c.bgr : c.gbr);
    return mix(now, next, smoothstep(0.8, 1.0, fract(t)));
}
