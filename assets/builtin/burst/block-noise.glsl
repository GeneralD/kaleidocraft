// Block Noise - blocks jump out of place as if the data broke
uniform float progress;
vec3 effect(vec2 uv) {
    float tick = floor(time * 11.0);
    vec2 block = floor(uv * vec2(14.0, 10.0));
    float broken = step(0.62, hash(block + tick * 3.7)) * sin(3.14159 * clamp(progress, 0.0, 1.0));
    vec2 jump = vec2(hash(block + tick) - 0.5, hash(block.yx + tick) - 0.5) * 0.3;
    vec2 at = fract(uv + jump * step(0.01, broken));
    vec3 c = cam(at);
    vec3 crushed = floor(c * 5.0) / 4.0;
    return mix(c, crushed.gbr, step(0.55, broken) * step(0.8, hash(block * 1.3 + tick)));
}
