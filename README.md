# KaleidoCraft

![macOS](https://img.shields.io/badge/macOS-12%2B-000000?logo=apple) ![Rust](https://img.shields.io/badge/Rust-1.96%2B-DEA584?logo=rust) ![UI](https://img.shields.io/badge/UI-egui-blue) ![GPU](https://img.shields.io/badge/filters-GLSL-5586A4) ![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue) ![Homebrew](https://img.shields.io/badge/brew-generald%2Ftap-FBB040?logo=homebrew&logoColor=white) [![coverage](https://codecov.io/gh/GeneralD/kaleidocraft/graph/badge.svg)](https://app.codecov.io/gh/GeneralD/kaleidocraft)

<p align="center"><img src="assets/icon/icon.png" alt="KaleidoCraft app icon: an octopus" width="160"> <a href="https://app.codecov.io/gh/GeneralD/kaleidocraft"><img src="https://codecov.io/gh/GeneralD/kaleidocraft/graphs/sunburst.svg" alt="Coverage sunburst" width="160"></a></p>

**A desktop camera app for macOS** that layers a background, a face look and a
filter over your camera picture, all on your own Mac. Take photos and videos with
it, or send the picture to video-call apps through OBS Virtual Camera.

![KaleidoCraft — a face look and a cherry-blossom background applied to the camera picture](docs/assets/hero.png)

## Install

```bash
brew install --cask generald/tap/kaleidocraft
```

This installs a prebuilt app for Apple Silicon Macs. The app is not signed with
an Apple Developer ID or notarized, so the cask removes the download quarantine
to let macOS open it. If you would rather not run a prebuilt file that way,
[build it yourself](#build-and-run). Releases are signed with a
self-signed certificate of the project's own, so later versions are expected to
keep the camera, microphone and screen recording permissions; a build you make
yourself is signed ad-hoc and asks again after each rebuild. Upgrading from 0.9.0 or earlier, the old permissions no longer match: reset them
once, then open the app again and allow them when asked:

```bash
tccutil reset Camera io.github.generald.kaleidocraft
tccutil reset Microphone io.github.generald.kaleidocraft
tccutil reset ScreenCapture io.github.generald.kaleidocraft
```

Captions of other people (the sound this Mac plays) also need Screen & System
Audio Recording: allow KaleidoCraft there. If that does not take effect, quit
and reopen the app.

## Features

- **149 GPU filters** in six categories (Color, Film, Glitch, Art, Warp, Mood),
  previewed live on each card. Search by name (<kbd>⌘</kbd> + <kbd>F</kbd>), mark
  favorites, and order them by drag (or modifier + arrow keys on a focused card): the
  first ten favorites take <kbd>⌘</kbd> + <kbd>1</kbd>–<kbd>9</kbd>, <kbd>0</kbd>.
  Shortcuts are positional — a favorite moved up takes the key of its new place,
  and favorites held on sparse digits are compacted upward. <kbd>⌘</kbd> + <kbd>Return</kbd> takes a photo and <kbd>⌘</kbd> +
  <kbd>R</kbd> starts and stops a recording. <kbd>⌘</kbd> + <kbd>,</kbd> opens
  Settings.
- **Background**: keep the room, blur it, or replace it with one of 48 built-in
  scenes (nature, city, room, fantasy) or a picture of your own. Your pictures are
  also listed under **My pictures**, where the cross on a card deletes one (click
  twice; the original file stays where it is; a picture in use gives way to Blur).
  Under **Online** you can search [Wallhaven](https://wallhaven.cc) for wide
  pictures of at least 1920×1080; the one you pick is saved to My pictures. Only
  its "general" pictures marked safe for work are listed. Each picture belongs to
  its owner, so check before using one for more than your own background.
- **Face**: touch-ups (smooth skin, brighten, dark circles, bright eyes) and
  make-up (lips, blush, eyeshadow, eyeliner, lashes, brows, each with its own
  colour), 12 one-click looks, and your own saved looks.
- **Layering**: background and face are applied to the camera picture first, then
  the filter to the whole result.
- **Photos and videos**: photos go to `~/Pictures/KaleidoCraft Photo/`; videos are
  encoded with `ffmpeg` (H.264, no sound).
- **Virtual camera**: whenever the camera is running, the filtered picture also
  goes to OBS Virtual Camera, so Zoom, Meet, Teams and others can use it. There
  is no switch to turn on. After you stop the camera, the others see black until
  you quit the app.
- **FX**: 24 short effects (station colour bars, torn stripes, static,
  lost sync, a tube switching off, kaleidoscope, dissolve, neon edges, night
  vision and more), 0.8 to 3 seconds each. Click a card and it lies over
  whatever you send, the live picture or a Decoy clip, so it can hide the
  moment you switch.
  Heart the ones you use; they are listed first, and up to ten of them take
  the number keys 1 to 0, which fire them from any tab. A Decoy recording
  never includes them.
- **Decoy**: record a clip of yourself (no length limit), then send it to the
  virtual camera when you step away, so the others still see you at your desk.
  It plays ping-pong (forwards, then backwards, with no seam), loops, or plays
  once and fades back to live. Keep several clips, star the ones to keep (the
  oldest unstarred clips beyond a limit you set in Settings are removed).
  Clicking a card only sets the clip as your Decoy and previews it on the card;
  nothing is sent until you press Play Decoy in the side panel (the cross beside
  it puts the Decoy away, so it cannot go out by mistake), or use
  <kbd>⌘</kbd> + <kbd>D</kbd> or the menu bar item. While it plays, the side
  preview shows the clip that is being sent. Clips are recorded as the others would see them (with your background,
  face and filter), and need `ffmpeg` and OBS Virtual Camera.
- **Telop**: open the **Telop** tab and pick a look (18 of them: bare colored ones like
  Variety, Splash, Pop, Candy, Neon or Sunset come first, then a few on a band such as
  News or Highlighter; each card shows how it will look), and what you say appears
  as a telop at the bottom of the picture, on the preview, in the virtual camera,
  and in photos and videos. Heart a look to keep it under Favorites. **Off** stops it, and so does the cross on the Telop row of the side panel, and the menu bar item switches it
  too. Pick the language you speak in Settings: Japanese, English, or *Same as
  this Mac*, which uses the system language, except that a first language written
  for this Mac's region but mostly spoken elsewhere (English (Japan), say, on a
  Mac set to Japan) gives way to a preferred language that belongs to the region. Choose Japanese
  or English by hand to set it yourself. The voice is recognized on your Mac with Apple's speech
  recognition, so it never leaves it; the first use downloads the language model
  and asks for the microphone. Needs macOS 26 or
  later; on older versions the tab is not shown.
  - **Display**: *Subtitle* (fixed at the bottom) or *Niconico* (each finished
    sentence scrolls across the picture from right to left, in a free row picked
    at random).
  - **Width**: keep the telop inside a part of the picture (20–100%, left, centre or
    right), for a video call that shows only a part of it.
  - **Listen to** (Settings): *My microphone*, *Other people* (the sound this Mac
    plays, such as the others in a Meet call; needs Screen & System Audio
    Recording; if that does not take effect, quit and reopen the app) or *Both*.
  - **Virtual audio devices**: with one such as Boom3D, echo cancellation can
    fail, and the other people's words can come back through your microphone.
    The app hides your own words that repeat what the other people just said,
    but built-in speakers or headphones tend to work best.
  - **You and other people** (with *Both*): what you say and what other people
    say are separate telops, each in its own look. The **Whose look** switch on
    the Telop tab (*Me* / *Other people*) says whose look a card puts on; other
    people wear your look until you give them one of their own. With one
    source, only that speaker's look is there to choose.
  - **Stack** (with *Both* and *Subtitle*): *Speaking order* (who began
    speaking first on top), *Other people on top*, *Me on top*, or *Latest
    only* (a new sentence of one replaces the other's). One speaker alone sits
    at the bottom. In *Niconico* the comments of both share the rows.
- **Menu bar**: <kbd>⌃</kbd> + <kbd>⌥</kbd> + <kbd>K</kbd> opens the menu from
  any app (change or clear it in Settings). Then a number fires that favorite
  effect and <kbd>D</kbd> plays or stops the Decoy, so a whole switch is
  <kbd>⌃⌥K</kbd> <kbd>3</kbd>, <kbd>⌃⌥K</kbd> <kbd>D</kbd>. While the menu is
  open, <kbd>⌘</kbd> + <kbd>O</kbd> shows the window, <kbd>⌘</kbd> +
  <kbd>,</kbd> opens Settings and <kbd>⌘</kbd> + <kbd>Q</kbd> quits. Menu bar
  mode also hides the Dock icon and keeps the app there.
- **Private by design**: the app goes on the network only when you search under
  **Online**: your search words and the pictures you look at go to and from
  wallhaven.cc. Camera pictures never leave your Mac through the app itself (the
  apps that use the virtual camera see them), and face and person detection run
  on the device with Apple's Vision framework.

| Filters | Backgrounds |
|---|---|
| ![The filter list, each card showing the filter on the sample portrait](docs/assets/filters.png) | ![A fantasy scene behind the person, with a bloom filter on top](docs/assets/backgrounds.png) |

While no camera is running, an AI-generated portrait of a person who does not
exist (marked SAMPLE) stands in, so filters, backgrounds and looks can be tried
out. It only appears in the preview: never in a photo, a video or the virtual
camera.

## Requirements

- macOS 12 Monterey or later (person segmentation needs it). Tested on Apple
  Silicon; Intel Macs are untested.
- Optional: macOS 26 or later for captions (the rest runs on macOS 12).
- Optional: [ffmpeg](https://ffmpeg.org/) for video recording
  (`brew install ffmpeg`).
- Optional: [OBS Studio](https://obsproject.com/) for the virtual camera. Start
  its virtual camera once so the device exists, then stop it: do not run it at
  the same time as KaleidoCraft, as the two pictures mix and quitting KaleidoCraft
  stops what OBS sends. This path is experimental.

## Build and run

Building needs Rust 1.96 or later and the Xcode Command Line Tools (for
`codesign`, and `swiftc` for the captions bridge). With a macOS 26 SDK (Xcode 26)
the captions are built in; with an older one the build still works and the
captions are left out.

```bash
./make_app.sh               # builds dist/KaleidoCraft.app
open dist/KaleidoCraft.app
```

`cargo run --release` works too. macOS only asks for camera access for a real app
bundle, so when the bare program starts it wraps itself in a small signed bundle
under `~/Library/Application Support/kaleidocraft/` and relaunches through it.

Settings, favorites and saved looks live in
`~/Library/Application Support/kaleidocraft/settings.json`. Start with `--reset`
to forget them.

## Writing a filter

Built-in filters are plain GLSL files in `assets/builtin/<category>/<id>.glsl`,
embedded at build time by `build.rs`, so adding a filter means adding a file.
The first line names it, and a short filter only needs `effect`:

```glsl
// Wobble - Makes the picture wobble
vec3 effect(vec2 uv) {
    uv.x += 0.01 * sin(uv.y * 40.0 + time * 4.0);
    return cam(uv);
}
```

`assets/filters/prelude.glsl` supplies the helpers: `cam`, `luma`, `hash`,
`noise`, `hsv`, `edge`, `centred`, `placed`, `time` and `uImageSize`. A file
with its own `#ifdef VERTEX_SHADER` / `#ifdef FRAGMENT_SHADER` parts is used as
is. `cargo test` checks that every built-in is complete, and this compiles each
one on the GPU and reports the ones that fail or change nothing:

```bash
KALEIDOCRAFT_DEBUG_FILTERS=1 cargo run --release -- --screenshot /tmp/kaleidocraft-check.png
```

## Credits

- The sample portrait, the 48 background scenes and the icon drawing were
  generated with [Z-Image-Turbo](https://huggingface.co/Tongyi-MAI/Z-Image-Turbo)
  (Apache-2.0). The portrait shows a person who does not exist.
- Fonts: Orbitron, Inter, M PLUS 1p and Kalam, under the SIL Open Font License
  1.1. See [`assets/fonts/`](assets/fonts/).
- Icons: [Phosphor Icons](https://phosphoricons.com/) through
  [`egui-phosphor`](https://crates.io/crates/egui-phosphor), under the MIT
  License, Copyright (c) 2020-present Phosphor Icons.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
