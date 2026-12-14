// CCTV - Grainy security camera
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float l = luma(cam(placed(q * (1.0 - 0.12 * dot(q, q))))) * 1.2 - 0.05;
    float grain = (hash(uv * uImageSize + fract(time * 7.0) * 50.0) - 0.5) * 0.18;
    float roll = (1.0 - smoothstep(0.0, 0.03, abs(fract(uv.y + time * 0.07) - 0.5))) * 0.15;
    float scan = 0.92 + 0.08 * sin(uv.y * uImageSize.y * 1.5);
    return vec3(l + grain + roll) * scan * vec3(0.85, 1.0, 0.9) * (1.0 - smoothstep(0.35, 1.0, length(q)));
}
