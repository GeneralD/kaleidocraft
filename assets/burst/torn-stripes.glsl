// Torn Stripes - red, yellow and pink lines tear down the picture
uniform float progress;
vec3 effect(vec2 uv) {
    float tick = floor(time * 14.0);
    float column = floor(uv.x * 90.0);
    float pick = hash(vec2(column, tick));
    vec3 tint = pick < 0.33 ? vec3(1.0, 0.08, 0.12) : pick < 0.66 ? vec3(1.0, 0.88, 0.05) : vec3(1.0, 0.18, 0.66);
    float lit = step(0.5, hash(vec2(column * 3.1, tick + 7.0)));
    float tear = (noise(vec2(uv.y * 30.0, time * 25.0)) - 0.5) * 0.08;
    vec3 c = cam(vec2(fract(uv.x + tear), uv.y));
    float strength = sin(3.14159 * clamp(progress, 0.0, 1.0));
    return mix(c, tint, lit * clamp(strength * 1.8, 0.0, 0.92));
}
