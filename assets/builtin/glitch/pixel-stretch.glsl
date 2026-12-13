// Pixel Stretch - Rows pulled sideways
vec3 effect(vec2 uv) {
    float row = floor(uv.y * 60.0);
    float t = floor(time * 4.0);
    float hit = step(0.83, hash(vec2(row, t)));
    float from = hash(vec2(row, t + 1.0)) * 0.7;
    vec2 at = vec2(hit > 0.5 && uv.x > from ? from + (uv.x - from) * 0.08 : uv.x, uv.y);
    return cam(at);
}
