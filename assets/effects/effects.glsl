// Touch-up and background for the camera picture, before any filter.
// u_face: R = face skin, G = lips, B = cheeks, A = brows. u_eyes: R = eyeshadow, G = liner,
// B = inside the eye, A = under the eye. u_lashes: eyelashes. u_person: how much a spot is a person.
uniform sampler2D u_camera;
uniform sampler2D u_face;
uniform sampler2D u_person;
uniform sampler2D u_back;
uniform sampler2D u_eyes;
uniform sampler2D u_lashes;
uniform vec2 uImageSize;
uniform vec2 uBackScale;
uniform float uSmooth;
uniform float uBrighten;
uniform float uUnderEye;
uniform float uBrightEyes;
uniform float uLips;
uniform float uBlush;
uniform float uShadow;
uniform float uLiner;
uniform float uLashes;
uniform float uBrows;
uniform vec3 uLipColor;
uniform vec3 uBlushColor;
uniform vec3 uShadowColor;
uniform float uMode; // 0 keep the room, 1 blur it, 2 show a picture instead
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
// Evenly spread spots inside a circle of radius 1.
vec2 spot(int i, int n) {
    float a = float(i) * 2.39996;
    return vec2(cos(a), sin(a)) * sqrt((float(i) + 0.5) / float(n));
}

// Average the neighbours that look alike, so skin evens out while edges stay sharp.
vec3 smoothed(vec3 c) {
    vec2 step_ = vec2(uImageSize.y * 0.013) / uImageSize;
    vec3 sum = c;
    float total = 1.0;
    for (int i = 0; i < 32; i++) {
        vec3 s = texture2D(u_camera, varTex0 + spot(i, 32) * step_).rgb;
        vec3 d = s - c;
        float w = exp(-dot(d, d) * 55.0);
        sum += s * w;
        total += w;
    }
    return sum / total;
}

// The room out of focus; spots that belong to the person are left out so no halo forms.
vec3 blurred_room() {
    vec2 step_ = vec2(uImageSize.y * 0.045) / uImageSize;
    vec3 sum = vec3(0.0);
    float total = 0.0;
    for (int i = 0; i < 64; i++) {
        vec2 at = varTex0 + spot(i, 64) * step_;
        float w = 1.0 - texture2D(u_person, at).r * 0.98;
        sum += texture2D(u_camera, at).rgb * w;
        total += w;
    }
    return sum / max(total, 0.001);
}

float brightness(vec3 c) {
    return dot(c, vec3(0.299, 0.587, 0.114));
}

void main() {
    vec3 c = texture2D(u_camera, varTex0).rgb;
    vec4 face = texture2D(u_face, varTex0);
    vec4 eyes = texture2D(u_eyes, varTex0);
    float skin = face.r;
    if (skin * uSmooth > 0.001) {
        c = mix(c, smoothed(c), skin * uSmooth * 0.95);
    }
    // Dark circles: lift the shade under the eye and take some of its blue away.
    vec3 lifted = (1.0 - (1.0 - c) * (1.0 - c * 0.55)) * vec3(1.03, 1.0, 0.96);
    c = mix(c, lifted, eyes.a * uUnderEye * 0.8);
    // Screen blend with itself: lifts the middle tones, leaves black and white alone.
    c = mix(c, 1.0 - (1.0 - c) * (1.0 - c * 0.3), skin * uBrighten);

    // Blush and eyeshadow stain the skin, so its texture stays.
    vec3 blush = uBlushColor / max(max(uBlushColor.r, uBlushColor.g), max(uBlushColor.b, 0.01));
    c = mix(c, c * mix(vec3(1.0), blush, 0.65) + uBlushColor * 0.05, face.b * uBlush);
    vec3 stained = c * mix(vec3(1.0), uShadowColor * 1.35, 0.85);
    c = mix(c, mix(stained, uShadowColor, 0.16), eyes.r * uShadow);

    // Lips take the hue of the colour and keep their own light and shade.
    // Not much brighter than the colour itself, so skin at the edge of the mask does not glow.
    vec3 lipstick = uLipColor * min(brightness(c) / max(brightness(uLipColor), 0.05), 1.3);
    lipstick = mix(lipstick, uLipColor, 0.25);
    c = mix(c, lipstick, face.g * uLips * 0.8);

    // Brows: darken the hairs much more than the skin between and around them.
    float hairs = 1.0 - 0.75 * smoothstep(0.35, 0.65, brightness(c));
    c = mix(c, c * vec3(0.56, 0.48, 0.44), face.a * uBrows * hairs);

    // Inside the eye: whiten what is pale (not the iris or the lashes) and add a little contrast.
    float light = brightness(c);
    float top = max(c.r, max(c.g, c.b));
    float colourful = (top - min(c.r, min(c.g, c.b))) / max(top, 0.001);
    float white = eyes.b * smoothstep(0.25, 0.55, light) * (1.0 - smoothstep(0.25, 0.55, colourful));
    c = mix(c, min(vec3(light) * 1.2 + vec3(0.02, 0.025, 0.035), 1.0), white * uBrightEyes);
    c = mix(c, (c - 0.4) * 1.18 + 0.42, eyes.b * uBrightEyes * 0.6);

    c = mix(c, vec3(0.09, 0.055, 0.055), eyes.g * uLiner * 0.92);
    c = mix(c, vec3(0.07, 0.045, 0.045), texture2D(u_lashes, varTex0).r * uLashes * 0.92);
    c = clamp(c, 0.0, 1.0);
    if (uMode > 0.5) {
        float person = smoothstep(0.3, 0.7, texture2D(u_person, varTex0).r);
        vec3 room = uMode > 1.5 ? texture2D(u_back, (varTex0 - 0.5) * uBackScale + 0.5).rgb : blurred_room();
        c = mix(room, c, person);
    }
    gl_FragColor = vec4(clamp(c, 0.0, 1.0), 1.0);
}
#endif
