// Mirror Twin - Left side doubled
vec3 effect(vec2 uv) {
    return cam(vec2(0.5 - abs(uv.x - 0.5), uv.y));
}
