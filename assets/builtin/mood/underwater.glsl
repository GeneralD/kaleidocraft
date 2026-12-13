// Underwater - Deep blue with light beams
vec3 effect(vec2 uv) {
    vec2 at = uv + vec2(sin(uv.y * 14.0 + time * 1.7), cos(uv.x * 11.0 + time * 1.3)) * 0.006;
    vec3 c = cam(at) * vec3(0.45, 0.82, 1.0) + vec3(0.0, 0.05, 0.11);
    float ray = noise(vec2((uv.x + uv.y * 0.35) * 9.0, time * 0.5)) * smoothstep(0.0, 1.0, uv.y);
    float caustic = pow(1.0 - abs(noise(at * 14.0 + time * 0.7) - 0.5) * 2.0, 8.0);
    return c + vec3(0.25, 0.55, 0.6) * (ray * ray * 0.55 + caustic * 0.18);
}
