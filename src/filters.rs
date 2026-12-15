//! The filter list: shaders carried inside the app (`assets/builtin/`, plain GLSL text).
//!
//! The short form of a shader only needs `vec3 effect(vec2 uv)`; the rest is added here.
//! Running a filter happens on the graphics card, see `gpu.rs`.

use crate::gpu::{Gpu, Params};
use crate::icons;

include!(concat!(env!("OUT_DIR"), "/builtins.rs"));

/// (key, label) in the order shown.
/// (folder and key, icon, label)
pub const CATEGORIES: [(&str, &str, &str); 6] = [
    ("color", icons::PALETTE, "Color"),
    ("film", icons::FILM_STRIP, "Film"),
    ("glitch", icons::LIGHTNING, "Glitch"),
    ("art", icons::PAINT_BRUSH, "Art"),
    ("warp", icons::SPIRAL, "Warp"),
    ("mood", icons::MOON, "Mood"),
];

const PRELUDE: &str = include_str!("../assets/filters/prelude.glsl");

#[derive(Clone, Debug)]
pub struct Filter {
    /// File name without extension ("none" for the empty entry).
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: &'static str,
    /// The shader text; `None` for the "None" entry and for a shader that cannot run.
    pub shader: Option<String>,
    /// Why this filter cannot run (shown instead of applying it).
    pub unsupported: Option<String>,
}

impl Filter {
    pub fn none() -> Filter {
        Filter { id: "none".into(), name: "None".into(), description: "No effect".into(), category: "", shader: None, unsupported: None }
    }

    pub fn can_run(&self) -> bool {
        self.shader.is_some()
    }

    /// A filter that changes the brightness of a large part of the picture more than three times
    /// in a second (WCAG 2.3.1) says so at the start of its description.
    pub fn flashes(&self) -> bool {
        self.description.starts_with("Flashing")
    }

    /// Run over a packed RGB picture; the "None" entry leaves it alone.
    pub fn apply(&self, gpu: &mut Gpu, rgb: &mut Vec<u8>, w: usize, h: usize, time: f32) -> Result<(), String> {
        let Some(src) = &self.shader else { return Ok(()) };
        gpu.compile(&self.id, src)?;
        let mut out = Vec::new();
        gpu.render(&self.id, rgb, w, h, time, &Params::new(), &mut out)?;
        *rgb = out;
        Ok(())
    }
}

// ---- reading -------------------------------------------------------------------------------

/// "// Name - what it does" on the first line gives the display name and description.
fn header_names(shader: &str, fallback: &str) -> (String, String) {
    let first = shader.lines().next().unwrap_or("").trim();
    let Some(text) = first.strip_prefix("//") else { return (fallback.to_string(), String::new()) };
    let text = text.trim();
    match text.split_once(" - ") {
        Some((n, d)) if !n.trim().is_empty() => (n.trim().to_string(), d.trim().to_string()),
        _ if !text.is_empty() => (text.to_string(), String::new()),
        _ => (fallback.to_string(), String::new()),
    }
}

/// The full shader for a file in either form, or why it is neither.
fn completed(source: String) -> Result<String, String> {
    if source.contains("FRAGMENT_SHADER") {
        return Ok(source);
    }
    if !source.contains("vec3 effect(") {
        return Err("The shader needs a `vec3 effect(vec2 uv)` function (or a full `#ifdef FRAGMENT_SHADER` part)".into());
    }
    Ok(format!("{PRELUDE}\n{source}\nvoid main() {{ gl_FragColor = vec4(clamp(effect(varTex0), 0.0, 1.0), 1.0); }}\n#endif\n"))
}

pub fn from_glsl(id: &str, category: &'static str, source: String) -> Filter {
    let (name, description) = header_names(&source, id);
    let (shader, unsupported) = match completed(source) {
        Ok(s) => (Some(s), None),
        Err(why) => (None, Some(why)),
    };
    Filter { id: id.into(), name, description, category, shader, unsupported }
}

pub fn builtins() -> impl Iterator<Item = Filter> {
    BUILTINS.iter().map(|(category, id, source)| from_glsl(id, category, (*source).to_string()))
}

/// "None", then the built-ins by category.
pub fn load_all() -> Vec<Filter> {
    std::iter::once(Filter::none()).chain(builtins()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Calls to `smoothstep` whose edges are numbers and not in rising order: GLSL leaves
    /// their result undefined, so drivers may draw them differently.
    fn backwards_smoothsteps(source: &str) -> usize {
        source
            .split("smoothstep(")
            .skip(1)
            .filter(|call| {
                let mut edges = call.splitn(3, ',').take(2).map(|edge| edge.trim().parse::<f32>());
                matches!((edges.next(), edges.next()), (Some(Ok(low)), Some(Ok(high))) if low >= high)
            })
            .count()
    }

    #[test]
    fn no_smoothstep_runs_backwards() {
        assert_eq!(backwards_smoothsteps("a = smoothstep(0.2, 0.1, x) + smoothstep(0.1, 0.2, y) + smoothstep(w, 0.1, z);"), 1);
        for (_, id, source) in BUILTINS {
            assert_eq!(backwards_smoothsteps(source), 0, "{id}");
        }
        assert_eq!(backwards_smoothsteps(PRELUDE), 0);
    }

    #[test]
    fn every_built_in_is_complete_and_uniquely_named() {
        let all: Vec<Filter> = builtins().collect();
        let promised = format!("**{} GPU filters**", all.len());
        assert!(include_str!("../README.md").contains(&promised), "the README does not say {promised}");
        let mut ids: Vec<&str> = all.iter().map(|f| f.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all.len(), "two filters share a file name");
        for f in &all {
            assert!(f.can_run(), "{}: {:?}", f.id, f.unsupported);
            assert!(!f.name.is_empty() && !f.description.is_empty(), "{}", f.id);
            assert!(CATEGORIES.iter().any(|c| c.0 == f.category), "{}", f.id);
        }
    }

    #[test]
    fn the_filters_that_flash_say_so_on_their_first_line() {
        let mut flashing: Vec<String> = builtins().filter(Filter::flashes).map(|f| f.id).collect();
        flashing.sort();
        assert_eq!(flashing, ["bad-signal", "hologram", "old-film", "strobe-negative", "super8"]);
    }

    #[test]
    fn header_variants_and_shader_rejection_are_answered() {
        // A name without a description, no comment at all, an empty comment.
        assert_eq!(header_names("// Just a name\nbody", "fallback"), ("Just a name".to_string(), String::new()));
        assert_eq!(header_names("vec3 effect(vec2 uv) { }", "fallback"), ("fallback".to_string(), String::new()));
        assert_eq!(header_names("//\nbody", "fallback"), ("fallback".to_string(), String::new()));
        // A full shader passes through; a shapeless file is rejected with the reason.
        let full = "#ifdef VERTEX_SHADER\n#endif\n#ifdef FRAGMENT_SHADER\n#endif".to_string();
        assert_eq!(completed(full.clone()).as_deref(), Ok(full.as_str()));
        assert!(completed("void nothing() {}".into()).expect_err("shapeless is no shader").contains("vec3 effect"));
    }

    #[test]
    fn a_short_shader_is_completed_and_named_from_its_first_line() {
        let f = from_glsl("x", "color", "// Wobble - makes it wobble\nvec3 effect(vec2 uv) { return cam(uv); }".into());
        assert_eq!((f.name.as_str(), f.description.as_str()), ("Wobble", "makes it wobble"));
        assert!(f.shader.is_some_and(|s| s.contains("VERTEX_SHADER") && s.contains("void main()")));
    }
}
