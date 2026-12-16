#![forbid(unsafe_code)]

mod app;
mod camera;
mod globe;
mod icons;
mod renderer;
mod scenery;
mod tile;

fn main() {
    if let Err(err) = app::mount() {
        web_sys::console::error_1(&err);
    }
}
