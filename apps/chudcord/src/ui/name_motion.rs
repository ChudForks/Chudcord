//! How Discord moves Nitro display names ("Display Name Styles").
//!
//! Read from Discord web 2026-12-27 (its `UserNameWithEffects` and that
//! component's keyframes): neon flickers, toon's shine runs down the letters,
//! pop bounces off its shadow and gummy squishes letter by letter, each in
//! 4 s rounds; prism's colours run along the name every 2 s. Solid and
//! gradient names stand still. In a profile the rounds repeat for as long as
//! it's open; in the DM list and the account panel only under the pointer.
//! With Reduced Motion, or while Chudcord isn't the window in front, nothing
//! moves.

use eframe::egui;
use std::time::Duration;

pub const NEON: u32 = 3;
pub const TOON: u32 = 4;
pub const POP: u32 = 5;
pub const PRISM: u32 = 7;
pub const GUMMY: u32 = 8;

/// Seconds a round takes, and prism's.
const ROUND: f32 = 4.0;
const PRISM_ROUND: f32 = 2.0;
/// Seconds each letter of a gummy name starts after the one before it.
const LETTER: f32 = 0.05;
/// Of a letter's round, how much it moves for.
const SQUISH: f32 = 0.35;
/// A name that wasn't drawn for this long (its profile was closed) starts
/// over. (Longer than any round stands still, when it isn't drawn either.)
const GONE: f64 = 3.0;

/// The rounds' `cubic-bezier` curves: neon's, and the others'.
const FLICKER: [f32; 4] = [0.24, 0.31, 0.36, 0.93];
const SPRING: [f32; 4] = [0.44, 0.29, 0.48, 1.0];

/// How long the name `id` has been moving, in seconds, while it should
/// (`play`); None while it stands still.
pub fn clock(ctx: &egui::Context, id: egui::Id, play: bool) -> Option<f32> {
    let id = id.with("name_motion");
    if !play || !super::animating() {
        ctx.data_mut(|d| d.remove::<(f64, f64)>(id));
        return None;
    }
    let now = ctx.input(|i| i.time);
    let started = ctx.data_mut(|d| {
        let (started, seen) = d.get_temp::<(f64, f64)>(id).unwrap_or((now, now));
        let started = if now - seen > GONE { now } else { started };
        d.insert_temp(id, (started, now));
        started
    });
    Some((now - started) as f32)
}

/// Asks for the frame that shows the name's next change: the very next one
/// while it moves, else the one its next round starts with. `letters`: how
/// many a gummy name has.
pub fn keep_moving(ctx: &egui::Context, effect: u32, time: f32, letters: usize) {
    let (from, to) = match effect {
        NEON => (0.15, 0.5),
        TOON => (0.05, 0.55),
        POP => (0.0, 0.5),
        PRISM => (0.0, 1.0),
        GUMMY => (0.0, (SQUISH + letters as f32 * LETTER / ROUND).min(1.0)),
        _ => return,
    };
    let at = (time / ROUND).fract();
    let wait = if at < from {
        (from - at) * ROUND
    } else if at <= to {
        0.0
    } else {
        (1.0 - at + from) * ROUND
    };
    // (At most 60 a second, whatever the screen can do.)
    ctx.request_repaint_after(Duration::from_secs_f32(wait.max(1.0 / 60.0)));
}

/// CSS `cubic-bezier(…)` at `x`.
fn eased([x1, y1, x2, y2]: [f32; 4], x: f32) -> f32 {
    let at = |a: f32, b: f32, t: f32| 3.0 * a * t * (1.0 - t).powi(2) + 3.0 * b * t * t * (1.0 - t) + t.powi(3);
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for _ in 0..14 {
        let t = (low + high) / 2.0;
        if at(x1, x2, t) < x {
            low = t;
        } else {
            high = t;
        }
    }
    at(y1, y2, (low + high) / 2.0)
}

/// The value `frames` (when, and what then) have at `at` of a round; `curve`
/// runs between each two of them, as in CSS. The last one holds.
fn keyed(frames: &[(f32, f32)], curve: [f32; 4], at: f32) -> f32 {
    let i = frames.iter().rposition(|(when, _)| *when <= at).unwrap_or(0);
    let (when, value) = frames[i];
    match frames.get(i + 1) {
        Some(&(next, then)) if then != value => value + (then - value) * eased(curve, ((at - when) / (next - when)).clamp(0.0, 1.0)),
        _ => value,
    }
}

/// How dimmed neon's white letters are (0 to 1).
pub fn neon_dim(time: f32) -> f32 {
    const FRAMES: [(f32, f32); 10] = [(0.0, 0.0), (0.15, 0.0), (0.16, 1.0), (0.18, 0.0), (0.20, 0.0), (0.22, 1.0), (0.23, 0.0), (0.25, 0.0), (0.28, 1.0), (0.50, 0.0)];
    keyed(&FRAMES, FLICKER, (time / ROUND).fract())
}

/// How far toon's shine has run down the letters (0 to 1).
pub fn toon_shine(time: f32) -> f32 {
    keyed(&[(0.0, 0.0), (0.05, 0.0), (0.55, 1.0)], SPRING, (time / ROUND).fract())
}

/// Pop: how far down its letters and their shadow are (in em; still, they
/// are at 0 and [`POP_SHADOW`]), and how far the shadow's shine has run.
pub fn pop(time: f32) -> (f32, f32, f32) {
    let at = (time / ROUND).fract();
    (
        keyed(&[(0.0, 0.0), (0.18, -0.05), (0.35, 0.08), (0.5, 0.0)], SPRING, at),
        keyed(&[(0.0, POP_SHADOW), (0.18, 0.13), (0.35, 0.0), (0.5, POP_SHADOW)], SPRING, at),
        keyed(&[(0.0, 0.0), (0.5, 1.0)], SPRING, at),
    )
}

/// How far under its letters pop's shadow stands, in em.
pub const POP_SHADOW: f32 = 0.08;

/// How far prism's colours have run (0 to 1, one repeat of them).
pub fn prism_run(time: f32) -> f32 {
    (time / PRISM_ROUND).fract()
}

/// How much wider and taller than usual a gummy name's letter `index` is.
pub fn gummy_squish(time: f32, index: usize) -> egui::Vec2 {
    let time = time - index as f32 * LETTER;
    if time <= 0.0 {
        return egui::Vec2::splat(1.0);
    }
    let at = (time / ROUND).fract();
    egui::vec2(
        keyed(&[(0.0, 1.0), (0.07, 1.28), (0.14, 0.82), (0.21, 1.10), (0.28, 0.96), (SQUISH, 1.0)], SPRING, at),
        keyed(&[(0.0, 1.0), (0.07, 0.72), (0.14, 1.18), (0.21, 0.90), (0.28, 1.04), (SQUISH, 1.0)], SPRING, at),
    )
}
