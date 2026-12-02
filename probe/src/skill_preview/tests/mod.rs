//! Tests for `skill_preview.rs`, one file per topic; shared helpers here.
mod drawing;
mod reading;
use super::*;
fn rgb(color: u32) -> u32 {
    color & 0xffff_ff00
}
fn near(p: Point, q: Point) -> bool {
    (p.0 - q.0).abs() < 0.01 && (p.1 - q.1).abs() < 0.01
}
fn frame() -> CameraFrame {
    CameraFrame {
        viewport: Rect {
            x: 0.,
            y: 0.,
            w: 1920.,
            h: 1080.,
        },
        minimap: Rect {
            x: 1600.,
            y: 750.,
            w: 320.,
            h: 330.,
        },
        center: (480., 480.),
        extent: (1024., 1024.),
        zoom: 1.,
    }
}
