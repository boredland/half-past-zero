//! For the trial of WebGPU (ticket #97) only: the page's address sets up a match and the picture, so
//! that the same scene can be drawn by both browser builds (`scripts/webgpu-trial/`).
//!
//! `?args=--spectate|--reveal|--ticks|9000` are the desktop's flags; `--ticks` runs the match on that
//! far before it is shown, `--menu pause` holds it there. `cascades`, `shadow` and `ssao` are numbers.

/// The flags in the page's address, or the command line's.
pub fn args() -> Vec<String> {
    #[cfg(target_arch = "wasm32")]
    return query("args").map(|a| a.split('|').map(str::to_owned).collect()).unwrap_or_default();
    #[cfg(not(target_arch = "wasm32"))]
    std::env::args().skip(1).collect()
}

/// The number the page's address gives for `name`.
pub fn number(name: &str) -> Option<usize> {
    query(name)?.parse().ok()
}

#[cfg(target_arch = "wasm32")]
fn query(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()?.get(name)
}

#[cfg(not(target_arch = "wasm32"))]
fn query(_name: &str) -> Option<String> {
    None
}

/// A line in the browser's console.
#[cfg(target_arch = "wasm32")]
pub fn say(line: &str) {
    use wasm_bindgen::JsCast;
    let log = || {
        let console = js_sys::Reflect::get(&js_sys::global(), &"console".into()).ok()?;
        let f = js_sys::Reflect::get(&console, &"log".into()).ok()?.dyn_into::<js_sys::Function>().ok()?;
        f.call1(&console, &line.into()).ok()
    };
    let _ = log();
}

/// Where the camera goes when the match starts, in place of the own base (`camera::rehome`).
pub static LOOK: std::sync::OnceLock<bevy::math::Vec3> = std::sync::OnceLock::new();
