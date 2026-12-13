// Added in front of a short filter (one that only has `vec3 effect(vec2 uv)`).
uniform sampler2D u_camera;
uniform vec2 uImageSize;
uniform float time;
varying vec2 varTex0;

#ifdef VERTEX_SHADER
attribute vec4 position;
attribute vec2 texture0;
void main() {
    varTex0 = texture0;
    gl_Position = vec4(position.xy, 0.0, 1.0);
}
#endif

#ifdef FRAGMENT_SHADER
vec3 cam(vec2 uv) { return texture2D(u_camera, uv).rgb; }
float luma(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }
float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float noise(vec2 p) {
    vec2 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}
vec3 hsv(float h, float s, float v) {
    vec3 k = clamp(abs(fract(h + vec3(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, 0.0, 1.0);
    return v * mix(vec3(1.0), k, s);
}
// How sharply brightness changes around a spot; `w` is the distance in pixels.
float edge(vec2 uv, float w) {
    vec2 p = w / uImageSize;
    float gx = luma(cam(uv + vec2(p.x, 0.0))) - luma(cam(uv - vec2(p.x, 0.0)));
    float gy = luma(cam(uv + vec2(0.0, p.y))) - luma(cam(uv - vec2(0.0, p.y)));
    return sqrt(gx * gx + gy * gy);
}
// Coordinates around the middle where circles stay round, and the way back.
vec2 centred(vec2 uv) { return (uv - 0.5) * vec2(uImageSize.x / uImageSize.y, 1.0); }
vec2 placed(vec2 q) { return q * vec2(uImageSize.y / uImageSize.x, 1.0) + 0.5; }
