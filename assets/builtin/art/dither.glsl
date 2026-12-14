// Dither - One-bit dotted screen
// The 2x2 threshold pattern, and the 4x4 one built from it.
float bayer2(vec2 a) { a = floor(a); return fract(a.x / 2.0 + a.y * a.y * 0.75); }
float bayer4(vec2 a) { return bayer2(0.5 * a) * 0.25 + bayer2(a); }
vec3 effect(vec2 uv) {
    float cell = max(1.0, floor(uImageSize.y / 360.0));
    vec2 p = floor(uv * uImageSize / cell);
    float l = luma(cam((p + 0.5) * cell / uImageSize));
    return mix(vec3(0.12, 0.1, 0.18), vec3(0.86, 0.9, 0.78), step(bayer4(p), l));
}
