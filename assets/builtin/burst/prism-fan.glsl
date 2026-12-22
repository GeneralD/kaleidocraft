// Prism Fan - the picture opens into a fan of coloured light
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    vec2 q = centred(uv);
    float radius = length(q);
    vec2 radial = q / max(radius, 0.001);
    vec2 tangent = vec2(-radial.y, radial.x);
    float wave = sin(time * 1.2 + radius * 9.0) * 0.008 * strength;
    vec2 spread = radial * (0.018 + 0.045 * radius) * strength + tangent * wave;
    vec3 centre = cam(uv);
    vec3 split = vec3(
        cam(clamp(uv + spread, 0.0, 1.0)).r,
        centre.g,
        cam(clamp(uv - spread, 0.0, 1.0)).b
    );
    vec3 halo = split + vec3(0.03, 0.0, 0.05) * strength * radius;
    return mix(centre, halo, strength);
}
