// Swirl - the room twists down a whirlpool and straightens out
uniform float progress;
vec3 effect(vec2 uv) {
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    vec2 q = centred(uv);
    float r = length(q);
    float turn = progress * 7.0 * strength * exp(-r * 2.4);
    float s = sin(turn);
    float c = cos(turn);
    q = mat2(c, -s, s, c) * q;
    q *= 1.0 - 0.12 * strength * exp(-r * 1.5);
    vec2 at = placed(q);
    vec3 spun = cam(clamp(at, 0.0, 1.0));
    float mist = (1.0 - smoothstep(0.0, 0.65, r)) * 0.08 * strength;
    return mix(cam(uv), spun + mist, strength);
}
