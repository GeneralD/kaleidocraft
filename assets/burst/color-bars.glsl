// Color Bars - the test card shown when a station signs off
uniform float progress;
vec3 effect(vec2 uv) {
    float column = floor(uv.x * 7.0);
    vec3 bar = column < 1.0 ? vec3(0.75) : column < 2.0 ? vec3(0.75, 0.75, 0.0) : column < 3.0 ? vec3(0.0, 0.75, 0.75)
        : column < 4.0 ? vec3(0.0, 0.75, 0.0) : column < 5.0 ? vec3(0.75, 0.0, 0.75) : column < 6.0 ? vec3(0.75, 0.0, 0.0) : vec3(0.0, 0.0, 0.75);
    // uv.y is 0 at the bottom: a strip of blocks under the bars, and the grey steps below that.
    if (uv.y < 0.12) bar = vec3(floor(uv.x * 10.0) / 9.0);
    else if (uv.y < 0.24) bar = vec3(mod(column, 2.0) * 0.55);
    float cut = smoothstep(0.0, 0.04, progress) * (1.0 - smoothstep(0.96, 1.0, progress));
    return mix(cam(uv), bar, cut);
}
