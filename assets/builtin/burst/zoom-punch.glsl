// Zoom Punch - the camera lunges into the middle and settles back
uniform float progress;
vec3 effect(vec2 uv) {
    float punch = sin(3.14159 * clamp(progress, 0.0, 1.0));
    float zoom = 1.0 + 0.5 * punch;
    vec2 q = (uv - 0.5) / zoom;
    vec2 base = q + 0.5;
    vec2 dir = normalize(q + vec2(0.0001));
    vec3 c = cam(clamp(base - dir * 0.006 * punch, 0.0, 1.0));
    c += cam(base) * 2.0;
    c += cam(clamp(base + dir * 0.006 * punch, 0.0, 1.0));
    c /= 4.0;
    float centre_light = 1.0 - smoothstep(0.2, 0.9, length(centred(uv)));
    return mix(cam(uv), c * (0.88 + 0.12 * centre_light), punch);
}
