// Pixel - Big square pixels
vec3 effect(vec2 uv) {
    vec2 cells = vec2(uImageSize.x / uImageSize.y, 1.0) * 64.0;
    return cam((floor(uv * cells) + 0.5) / cells);
}
