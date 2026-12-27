//! The Display Name Style window (Settings → Profiles): the font, effect and
//! colours of a Nitro display name beside a preview of it.
//!
//! What it offers and how it's laid out are Discord's (its "Display Name
//! Styles" modal, read from the web client 2026-12-27); its colours are the
//! Chudcord theme's. Fonts Discord offers for a while only are in
//! [`LIMITED`]: past their day they go from this window, from your draft and
//! from names, by themselves.

use super::button::{Button, Size};
use super::name_motion::{self, GUMMY, NEON, POP, PRISM, TOON};
use crate::app::Chudcord;
use crate::i18n::{tr, trf};
use crate::style::{bold_font, icon, icon_font, medium, overlay, rgb, Theme};
use discord::model::{DisplayNameStyle, User};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Frame, Key, Margin, Order, Rect, Response, RichText, Rounding, Sense, Stroke, Ui};
use std::collections::HashMap;
use std::time::Duration;

/// gg sans, the font names have without a style.
pub const DEFAULT_FONT: u32 = 11;
const SOLID: u32 = 1;
const GRADIENT: u32 = 2;

/// The fonts always offered, in Discord's order.
const FONTS: [(u32, &str); 12] = [
    (DEFAULT_FONT, "gg sans"),
    (12, "Tempo"),
    (3, "Sakura"),
    (4, "Jellybean"),
    (6, "Modern"),
    (7, "Medieval"),
    (8, "8Bit"),
    (10, "Vampyre"),
    (13, "Monkey Bars"),
    (14, "Mainframe"),
    (15, "Headbang"),
    (16, "Journal"),
];

/// The effects, in Discord's order, each with the colours it starts with
/// (Solid: the theme's own text colour).
const EFFECTS: [(u32, &str, &[u32]); 7] = [
    (SOLID, "Solid", &[]),
    (GRADIENT, "Gradient", &[0x2aaea6, 0xffc490]),
    (NEON, "Neon", &[0x691ded]),
    (TOON, "Toon", &[0xf42098]),
    (POP, "Pop", &[0x0fcf86]),
    (GUMMY, "Gummy", GUMMIES[0]),
    (PRISM, "Prism", PRISMS[0]),
];

/// The colours offered for the effects that take one.
const SINGLES: [u32; 6] = [0x24e36d, 0x1c98eb, 0xc32aff, 0xda0149, 0xf93722, 0xc6a615];
const GRADIENTS: [&[u32]; 5] = [&[0x2aaea6, 0xffc490], &[0xe45eff, 0x267de0], &[0x7e4fcb, 0x67cb98], &[0xefb4aa, 0xe46ce2], &[0xf5983c, 0xe55ae7]];
const GUMMIES: [&[u32]; 7] = [
    &[0xe9a9d5, 0xa9ddf0, 0xb9a7ee, 0xb9eacb],
    &[0xff6fc2, 0xf54fa8, 0xff9bd6, 0xd96ab7],
    &[0xffb57a, 0xff936f, 0xff7c78, 0xf06b8a],
    &[0xc4ed65, 0x98de60, 0x6ccd63, 0x45bc66],
    &[0x7cb8ff, 0x8ee0d0, 0x9d94f5, 0x66cff0],
    &[0xd77bff, 0xb56bff, 0xe45ce5, 0x8b6cff],
    &[0xd83a5f, 0xc94bcb, 0x8b5cff, 0xb06cff],
];
const PRISMS: [&[u32]; 3] = [
    &[0xfe9242, 0x35ed7e, 0xffe047, 0xff4cd2, 0x5865f2],
    &[0x7ee7d8, 0x7ccbff, 0x7f8cff, 0xb56dff, 0xf38ad8],
    &[0x7a0906, 0xc81e12, 0xf45a18, 0xff9500, 0xffd447],
];

/// A font Discord offers for a while only.
struct LimitedFont {
    id: u32,
    name: &'static str,
    promoted_by: &'static str,
    /// Its picture, which is on Discord's site.
    picture: &'static str,
    /// When it goes (Unix seconds): for everyone without full Nitro, and for
    /// good. Discord's own days for it.
    without_nitro: i64,
    ends: i64,
}

/// The limited-time fonts. One whose [`LimitedFont::ends`] has passed can
/// stay listed: it's how names that still say they have it lose it.
const LIMITED: [LimitedFont; 1] = [LimitedFont {
    id: 17,
    name: "Grand Theft Auto",
    promoted_by: "Rockstar Games",
    picture: "https://discord.com/assets/579afd38d2216da6.png",
    // 2026-12-13 and 2027-02-20, 18:00 UTC.
    without_nitro: 1_797_184_800,
    ends: 1_803_146_400,
}];

/// (Dev aid: `CHUDCORD_DEV_NOW` is another moment, in Unix seconds, to see a
/// font's time run out.)
fn now() -> i64 {
    if let Some(at) = crate::diagnostics::dev_var("CHUDCORD_DEV_NOW").ok().and_then(|v| v.parse().ok()) {
        return at;
    }
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Whether `font` was a limited-time one whose time is over: names with it
/// show in the usual font from then on.
pub fn gone(font: u32) -> bool {
    LIMITED.iter().any(|f| f.id == font && now() >= f.ends)
}

/// `style` without a font whose time is over, as Discord puts it back: in the
/// usual font, or no style at all when that font was all there was to it.
pub fn settled(style: Option<DisplayNameStyle>) -> Option<DisplayNameStyle> {
    let style = style?;
    if gone(style.font_id) { plain_is_none(DisplayNameStyle { font_id: DEFAULT_FONT, ..style }) } else { Some(style) }
}

/// The usual font in the usual colour is no style.
fn plain_is_none(style: DisplayNameStyle) -> Option<DisplayNameStyle> {
    (style.font_id != DEFAULT_FONT || style.effect_id != SOLID || !style.colors.is_empty()).then_some(style)
}

impl LimitedFont {
    /// Whether it can be picked at `now`, with full Nitro or without.
    fn offered(&self, nitro: bool, now: i64) -> bool {
        now < if nitro { self.ends } else { self.without_nitro }
    }

    /// "55D LEFT", counted as Discord does: a day begun is a day.
    fn time_left(&self, nitro: bool, now: i64) -> String {
        let left = (if nitro { self.ends } else { self.without_nitro } - now).max(0);
        let up = |unit: i64| (left + unit - 1) / unit;
        match left {
            86_400.. => trf("{n}D LEFT", &[("n", &up(86_400))]),
            3_600.. => trf("{n}H LEFT", &[("n", &up(3_600))]),
            _ => trf("{n}M LEFT", &[("n", &up(60))]),
        }
    }

    /// Who it's from, and who can still wear it for how long.
    fn about(&self, now: i64) -> String {
        let day = |at: i64| crate::dates::local(at).map(|d| crate::dates::format(&d, crate::dates::Format::LongDate)).unwrap_or_default();
        let (by, ends) = (self.promoted_by, day(self.ends));
        if now < self.without_nitro {
            let everyone = day(self.without_nitro);
            trf("Promoted by {company}, available to everyone through {date} and to Nitro members (excluding Nitro Basic) through {nitroDate}.", &[("company", &by), ("date", &everyone), ("nitroDate", &ends)])
        } else {
            trf("Promoted by {company}, available to Nitro members (excluding Nitro Basic) through {nitroDate}.", &[("company", &by), ("nitroDate", &ends)])
        }
    }
}

/// How many colours an effect takes.
fn takes(effect: u32) -> usize {
    match effect {
        GRADIENT => 2,
        GUMMY => 4,
        PRISM => 5,
        _ => 1,
    }
}

/// The colours an effect starts with.
fn first_colors(effect: u32) -> Vec<u32> {
    EFFECTS.iter().find(|(id, ..)| *id == effect).map(|(.., colors)| colors.to_vec()).unwrap_or_default()
}

/// The colours offered for an effect, the ones it starts with first.
fn offered_colors(effect: u32) -> Vec<Vec<u32>> {
    match effect {
        GRADIENT => GRADIENTS.iter().map(|c| c.to_vec()).collect(),
        GUMMY => GUMMIES.iter().map(|c| c.to_vec()).collect(),
        PRISM => PRISMS.iter().map(|c| c.to_vec()).collect(),
        _ => std::iter::once(first_colors(effect)).chain(SINGLES.iter().map(|c| vec![*c])).collect(),
    }
}

/// Discord's four gummy colours for the hue `hue` (in degrees).
fn gummy_of(hue: f32) -> Vec<u32> {
    [(-18.0, 0.54, 0.72), (-5.0, 0.66, 0.60), (9.0, 0.56, 0.68), (22.0, 0.60, 0.63)].iter().map(|(by, s, l)| packed(crate::style::hsl((hue + by).rem_euclid(360.0), *s, *l))).collect()
}

fn packed(c: Color32) -> u32 {
    u32::from(c.r()) << 16 | u32::from(c.g()) << 8 | u32::from(c.b())
}

/// What the window has picked so far.
pub struct StyleWindow {
    font: u32,
    effect: u32,
    /// The colours picked for each effect: going back to one finds them again.
    colors: HashMap<u32, Vec<u32>>,
    picking: Option<Picking>,
    /// The press under way closed the popup: letting go closes nothing more.
    spent: bool,
}

/// The custom colour's popup.
struct Picking {
    /// Which of the effect's colours it changes.
    stop: usize,
    /// Its own memory of that colour.
    hsv: [f32; 3],
    /// The colour as it's typed.
    hex: String,
    /// The tile it opened from, and the pass it opened in.
    from: Rect,
    opened: u64,
}

impl StyleWindow {
    /// Opened on `style`, the one the profile has.
    pub fn new(style: Option<&DisplayNameStyle>) -> Self {
        let style = settled(style.cloned());
        // (6 is an older gradient, with a glow; Discord offers only the other one.)
        let effect = match style.as_ref().map_or(SOLID, |s| s.effect_id) {
            6 => GRADIENT,
            e if EFFECTS.iter().any(|(id, ..)| *id == e) => e,
            _ => SOLID,
        };
        let mut colors = HashMap::new();
        if let Some(s) = style.as_ref().filter(|s| !s.colors.is_empty()) {
            let mut worn = s.colors.clone();
            let last = worn[worn.len() - 1];
            worn.resize(takes(effect), last);
            colors.insert(effect, worn);
        }
        Self { font: style.map_or(DEFAULT_FONT, |s| s.font_id), effect, colors, picking: None, spent: false }
    }

    /// The colours for the effect picked. (None: Solid in the theme's own.)
    fn current(&self) -> Vec<u32> {
        self.colors.get(&self.effect).cloned().unwrap_or_else(|| first_colors(self.effect))
    }

    /// What Apply makes of it.
    fn style(&self) -> Option<DisplayNameStyle> {
        plain_is_none(DisplayNameStyle { font_id: self.font, effect_id: self.effect, colors: self.current() })
    }

    /// Discord's "Surprise Me": any font but the limited-time ones, any
    /// effect, any of its colours.
    fn surprise(&mut self) {
        use rand::seq::SliceRandom;
        let mut rng = rand::thread_rng();
        if let (Some((font, _)), Some((effect, ..))) = (FONTS.choose(&mut rng), EFFECTS.choose(&mut rng)) {
            (self.font, self.effect, self.picking) = (*font, *effect, None);
            if let Some(colors) = offered_colors(*effect).choose(&mut rng) {
                self.colors.insert(*effect, colors.clone());
            }
        }
    }
}

const WIDTH: f32 = 800.0;
/// The options' column, its padding, and what that leaves.
const SIDE: f32 = 424.0;
const PAD: f32 = 24.0;
const ROOM: f32 = SIDE - 2.0 * PAD;
const HEAD: f32 = 64.0;
const FOOT: f32 = 72.0;
const GAP: f32 = 6.0;
const COLUMNS: usize = 4;
const CELL: egui::Vec2 = vec2((ROOM - (COLUMNS - 1) as f32 * GAP) / COLUMNS as f32, 68.0);
const SWATCH: f32 = 40.0;

/// A tile that can be picked, in the theme's colours.
fn pick_tile(ui: &Ui, t: &Theme, rect: Rect, id: egui::Id, tip: &str, picked: bool) -> Response {
    let resp = ui.interact(rect, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    super::a11y(&resp, egui::WidgetType::SelectableLabel, tip);
    ui.painter().rect_filled(rect, 8.0, overlay(if resp.hovered() { 0.14 } else { 0.08 }));
    outline(ui, t, rect, picked);
    resp
}

fn outline(ui: &Ui, t: &Theme, rect: Rect, picked: bool) {
    let (width, color) = if picked { (2.0, t.accent) } else { (1.0, t.border_subtle) };
    ui.painter().rect_stroke(rect.shrink(width / 2.0), 8.0 - width / 2.0, Stroke::new(width, color));
}

/// A section's title, with Discord's Nitro mark.
fn title(ui: &mut Ui, t: &Theme, text: &str) {
    ui.add_space(PAD);
    let (r, _) = ui.allocate_exact_size(vec2(ROOM, 20.0), Sense::hover());
    let g = ui.painter().layout_no_wrap(tr(text).to_string(), bold_font(16.0), t.header_primary);
    let w = g.size().x;
    ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, t.header_primary);
    super::settings::nav_icon(ui, "nitro", pos2(r.left() + w + 16.0, r.center().y), t.header_primary);
    ui.add_space(8.0);
}

/// Room for `n` tiles, [`COLUMNS`] to a row: where each goes.
fn grid(ui: &mut Ui, n: usize) -> impl Fn(usize) -> Rect {
    let rows = n.div_ceil(COLUMNS).max(1) as f32;
    let (area, _) = ui.allocate_exact_size(vec2(ROOM, rows * CELL.y + (rows - 1.0) * GAP), Sense::hover());
    move |i| Rect::from_min_size(area.min + vec2((i % COLUMNS) as f32 * (CELL.x + GAP), (i / COLUMNS) as f32 * (CELL.y + GAP)), CELL)
}

/// `colors` side by side in a rounded box.
fn paint_colors(ui: &Ui, rect: Rect, colors: &[u32]) {
    let n = colors.len().max(1);
    let w = rect.width() / n as f32;
    for (i, c) in colors.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + vec2(i as f32 * w, 0.0), vec2(w, rect.height()));
        let (left, right) = (if i == 0 { 8.0 } else { 0.0 }, if i + 1 == n { 8.0 } else { 0.0 });
        ui.painter().rect_filled(r, Rounding { nw: left, sw: left, ne: right, se: right }, rgb(*c));
    }
}

/// A bar of every hue, for the colours that only differ by it. `hue`: 0 to 1.
fn hue_bar(ui: &mut Ui, hue: &mut f32) -> bool {
    let (bar, resp) = ui.allocate_exact_size(vec2(150.0, 16.0), Sense::click_and_drag());
    let moved = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on());
    if let Some(at) = moved {
        *hue = ((at.x - bar.left()) / bar.width()).clamp(0.0, 0.999);
    }
    let color = |h: f32| rgb(gummy_of(h * 360.0)[1]);
    const STEPS: u32 = 24;
    let mut mesh = egui::Mesh::default();
    for i in 0..=STEPS {
        let f = i as f32 / STEPS as f32;
        for y in [bar.top() + 2.0, bar.bottom() - 2.0] {
            mesh.colored_vertex(pos2(bar.left() + f * bar.width(), y), color(f));
        }
    }
    for i in 0..STEPS {
        mesh.add_triangle(2 * i, 2 * i + 1, 2 * i + 2);
        mesh.add_triangle(2 * i + 1, 2 * i + 2, 2 * i + 3);
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    ui.painter().circle(pos2(bar.left() + *hue * bar.width(), bar.center().y), 7.0, color(*hue), Stroke::new(2.0_f32, Color32::WHITE));
    moved.is_some()
}

impl StyleWindow {
    /// The options: fonts, effects and colours.
    fn options(&mut self, ui: &mut Ui, t: &Theme, me: &User, name: &str, nitro: bool) {
        let now = now();
        ui.add_space(4.0 - PAD);
        title(ui, t, "Choose Font");
        let cell = grid(ui, FONTS.len());
        for (i, (id, label)) in FONTS.iter().enumerate() {
            let (rect, picked) = (cell(i), self.font == *id);
            let resp = pick_tile(ui, t, rect, egui::Id::new(("name_style_font", id)), label, picked);
            let font = crate::style::dns_family(*id).map_or_else(|| bold_font(20.0), |family| FontId::new(20.0, family));
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Gg", font, if picked { t.header_primary } else { t.text_normal });
            if resp.on_hover_text(*label).clicked() {
                self.font = *id;
            }
        }
        // (Only while there's time left: the section goes with the font.)
        for font in LIMITED.iter().filter(|f| f.offered(nitro, now)) {
            self.limited(ui, t, font, name, nitro, now);
        }

        title(ui, t, "Choose Effect");
        let cell = grid(ui, EFFECTS.len());
        for (i, (id, label, colors)) in EFFECTS.iter().enumerate() {
            let rect = cell(i);
            let label = tr(label);
            let resp = pick_tile(ui, t, rect, egui::Id::new(("name_style_effect", id)), label, self.effect == *id);
            let shown = User { id: me.id, display_name_styles: Some(DisplayNameStyle { font_id: DEFAULT_FONT, effect_id: *id, colors: colors.to_vec() }), ..Default::default() };
            let time = name_motion::clock(ui.ctx(), resp.id, true);
            super::paint_styled_name(&ui.painter_at(rect.shrink(2.0)), rect.center(), Align2::CENTER_CENTER, label, medium(16.0), &shown, t.header_primary, time);
            if resp.clicked() && self.effect != *id {
                (self.effect, self.picking) = (*id, None);
            }
        }

        title(ui, t, "Choose Colour");
        self.swatches(ui, t);
        ui.add_space(PAD);
    }

    /// The section of a limited-time font.
    fn limited(&mut self, ui: &mut Ui, t: &Theme, font: &LimitedFont, name: &str, nitro: bool, now: i64) {
        ui.add_space(16.0);
        let (r, _) = ui.allocate_exact_size(vec2(ROOM, 20.0), Sense::hover());
        let g = ui.painter().layout_no_wrap(tr("Limited Time Font").to_string(), medium(14.0), t.text_muted);
        let badge = ui.painter().layout_no_wrap(font.time_left(nitro, now), bold_font(12.0), t.header_primary);
        let pill = Rect::from_min_size(pos2(r.left() + g.size().x + 8.0, r.top() + 1.0), vec2(badge.size().x + 30.0, 18.0));
        ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, t.text_muted);
        ui.painter().rect_filled(pill, 9.0, overlay(0.12));
        // (A small clock.)
        let clock = pos2(pill.left() + 13.0, pill.center().y);
        ui.painter().circle_filled(clock, 6.0, t.header_primary);
        for to in [vec2(0.0, -3.5), vec2(2.5, 1.0)] {
            ui.painter().line_segment([clock, clock + to], Stroke::new(1.5_f32, t.surface_high));
        }
        ui.painter().galley(pos2(pill.left() + 22.0, pill.center().y - badge.size().y / 2.0), badge, t.header_primary);
        ui.add_space(6.0);

        let (rect, _) = ui.allocate_exact_size(vec2(ROOM, 64.0), Sense::hover());
        let picked = self.font == font.id;
        let resp = pick_tile(ui, t, rect, egui::Id::new(("name_style_font", font.id)), font.name, picked);
        // A wash of the theme's accent sets it apart from the others.
        let wash = |k: f32| t.accent.gamma_multiply(k);
        let mut mesh = egui::Mesh::default();
        let inner = rect.shrink(2.0);
        for (at, k) in [(inner.left_top(), 0.05), (inner.right_top(), 0.05), (inner.left_bottom(), 0.22), (inner.right_bottom(), 0.12)] {
            mesh.colored_vertex(at, wash(k));
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        ui.painter().add(egui::Shape::mesh(mesh));
        super::paint_contained(ui, Rect::from_center_size(pos2(rect.left() + 34.0, rect.center().y), vec2(36.0, 36.0)), egui::Image::new(font.picture).show_loading_spinner(false));
        let family = crate::style::dns_family(font.id).map_or_else(|| bold_font(26.0), |family| FontId::new(26.0, family));
        ui.painter_at(rect.shrink(8.0)).text(pos2(rect.left() + 62.0, rect.center().y), Align2::LEFT_CENTER, name, family, if picked { t.header_primary } else { t.text_normal });
        if resp.on_hover_text(font.name).clicked() {
            self.font = font.id;
        }
        ui.add_space(6.0);
        ui.add(egui::Label::new(RichText::new(font.about(now)).size(12.0).color(t.text_muted)).wrap().selectable(false));
    }

    /// The colours: your own first, then the ones offered.
    fn swatches(&mut self, ui: &mut Ui, t: &Theme) {
        let offered = offered_colors(self.effect);
        let current = self.current();
        let own = !offered.contains(&current);
        let (row, _) = ui.allocate_exact_size(vec2(ROOM, SWATCH), Sense::hover());
        let at = |i: usize| Rect::from_min_size(row.min + vec2(i as f32 * (SWATCH + 8.0), 0.0), vec2(SWATCH, SWATCH));

        let custom = at(0);
        let resp = pick_tile(ui, t, custom, egui::Id::new("name_style_custom"), tr("Custom Colour"), own);
        if own {
            paint_colors(ui, custom, &current);
            outline(ui, t, custom, true);
        }
        // (Dark on a light colour, light on a dark one.)
        let light = own && current.first().is_some_and(|c| crate::style::luminance(rgb(*c)) > 0.4);
        ui.painter().text(custom.center(), Align2::CENTER_CENTER, icon::EDIT, icon_font(14.0), if light { Color32::BLACK } else if own { Color32::WHITE } else { t.interactive_normal });
        if resp.on_hover_text(tr("Custom Colour")).clicked() && self.picking.is_none() {
            self.pick(0, custom, ui.ctx().cumulative_pass_nr(), t);
        }

        for (i, colors) in offered.into_iter().enumerate() {
            let rect = at(i + 1);
            let picked = !own && colors == current;
            let tip = colors.iter().map(|c| format!("#{c:06X}")).collect::<Vec<_>>().join(", ");
            let tip = if colors.is_empty() { tr("Default").to_string() } else { tip };
            let resp = pick_tile(ui, t, rect, egui::Id::new(("name_style_colour", i)), &tip, picked);
            if colors.is_empty() {
                ui.painter().rect_filled(rect, 8.0, t.header_primary);
            } else {
                paint_colors(ui, rect, &colors);
            }
            if picked {
                // (A line of the window's own colour keeps the edge off a swatch like it.)
                ui.painter().rect_stroke(rect.shrink(3.0), 5.0, Stroke::new(2.0_f32, t.surface_high));
                outline(ui, t, rect, true);
            }
            if resp.on_hover_text(tip).clicked() {
                self.colors.insert(self.effect, colors);
                self.picking = None;
            }
        }
    }

    /// Opens the popup on the effect's colour `stop`.
    fn pick(&mut self, stop: usize, from: Rect, opened: u64, t: &Theme) {
        let mut colors = self.current();
        if colors.is_empty() {
            colors.push(packed(t.header_primary));
        }
        let c = rgb(colors[stop.min(colors.len() - 1)]);
        let hsva = egui::ecolor::Hsva::from(c);
        self.picking = Some(Picking { stop, hsv: [hsva.h, hsva.s, hsva.v], hex: format!("#{:06X}", packed(c)), from, opened });
        self.colors.insert(self.effect, colors);
    }

    /// The custom colour's popup, over the window.
    fn picker(&mut self, ctx: &egui::Context, t: &Theme) {
        let Some(mut p) = self.picking.take() else { return };
        let effect = self.effect;
        let mut colors = self.current();
        p.stop = p.stop.min(colors.len().saturating_sub(1));
        let area = egui::Area::new(egui::Id::new("name_style_picker")).order(Order::Tooltip).pivot(Align2::LEFT_BOTTOM).fixed_pos(p.from.left_top() - vec2(0.0, 8.0)).constrain(true).show(ctx, |ui| {
            let shadow = egui::epaint::Shadow { offset: vec2(0.0, 8.0), blur: 24.0, spread: 0.0, color: Color32::from_black_alpha(90) };
            Frame::none().fill(t.bg_floating).rounding(8.0).stroke(Stroke::new(1.0_f32, t.border_subtle)).shadow(shadow).inner_margin(Margin::same(12.0)).show(ui, |ui| {
                ui.set_width(150.0);
                ui.spacing_mut().item_spacing = vec2(6.0, 10.0);
                if effect == GUMMY {
                    // Its four colours belong together: only their hue is yours.
                    if hue_bar(ui, &mut p.hsv[0]) {
                        colors = gummy_of(p.hsv[0] * 360.0);
                    }
                    return;
                }
                if colors.len() > 1 {
                    ui.horizontal(|ui| {
                        for (i, c) in colors.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                            let edge = if i == p.stop { Stroke::new(2.0_f32, t.accent) } else { Stroke::new(1.0_f32, t.border_subtle) };
                            ui.painter().circle(r.center(), 10.0, rgb(*c), edge);
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && i != p.stop {
                                p.stop = i;
                                p.hex = format!("#{c:06X}");
                            }
                        }
                    });
                }
                let mut color = rgb(colors[p.stop]);
                if super::server_settings::tag_page::color_square(ui, &mut p.hsv, &mut color) {
                    colors[p.stop] = packed(color);
                    p.hex = format!("#{:06X}", colors[p.stop]);
                }
                let typed = ui.add(egui::TextEdit::singleline(&mut p.hex).char_limit(7).desired_width(150.0).font(medium(14.0)).margin(Margin::symmetric(8.0, 6.0)));
                if typed.changed() {
                    if let Some(c) = Some(p.hex.trim().trim_start_matches('#')).filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()) {
                        colors[p.stop] = c;
                    }
                }
            });
        });
        let pass = ctx.cumulative_pass_nr();
        if pass <= p.opened + 1 {
            ctx.move_to_top(area.response.layer_id);
        }
        self.colors.insert(effect, colors);
        // (A press on the tile it opened from leaves it open.)
        let on_tile = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|at| p.from.contains(at));
        if pass > p.opened + 1 && !on_tile && super::pressed_outside(ctx, area.response.rect) {
            self.spent = true;
        } else {
            self.picking = Some(p);
        }
    }
}

impl Chudcord {
    /// The window, while it's open.
    pub(super) fn name_style_window(&mut self, ctx: &egui::Context, t: &Theme) {
        let Some(mut w) = self.profile_editor.style_window.take() else {
            self.profile_editor.close_popup();
            return;
        };
        let nitro = self.full_nitro();
        // A font whose time ran out while the window was open goes from it.
        if LIMITED.iter().any(|f| f.id == w.font && !f.offered(nitro, now())) {
            w.font = DEFAULT_FONT;
        }
        // (The time left counts down.)
        ctx.request_repaint_after(Duration::from_secs(30));
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        let mut close = escape && w.picking.is_none();
        if escape {
            w.picking = None;
        }
        let worn = self.profile_editor.draft.style.clone();
        let mut picked: Option<Option<DisplayNameStyle>> = None;
        let screen = ctx.screen_rect();
        let size = vec2(WIDTH.min(screen.width() - 48.0), 680.0_f32.min(screen.height() - 64.0));
        let outside = super::guild_pages::modal_frame_on(ctx, t, "name_style", Order::Tooltip, size.x, |ui| {
            let (full, _) = ui.allocate_exact_size(size, Sense::hover());
            let foot = full.with_min_y(full.bottom() - FOOT);
            let left = Rect::from_min_max(pos2(full.left(), full.top() + HEAD), pos2(full.left() + SIDE, foot.top()));
            let right = Rect::from_min_max(pos2(left.right(), full.top()), pos2(full.right(), foot.top()));

            ui.painter().rect_filled(right, Rounding { nw: 0.0, ne: 12.0, sw: 0.0, se: 0.0 }, t.bg_tertiary);
            ui.painter_at(full.with_max_x(left.right())).text(pos2(full.left() + PAD, full.top() + HEAD / 2.0), Align2::LEFT_CENTER, tr("Change Display Name Style"), bold_font(20.0), t.header_primary);

            let (me, name) = self.name_style_preview(ui, t, right, w.style().as_ref());
            let mut column = ui.new_child(egui::UiBuilder::new().max_rect(left).layout(egui::Layout::top_down(egui::Align::Min)));
            column.set_clip_rect(left.intersect(ui.clip_rect()));
            crate::ui::scroll::vertical().id_salt("name_style_options").auto_shrink([false, false]).show(&mut column, |ui| {
                Frame::none().inner_margin(Margin { left: PAD, right: PAD, top: 0.0, bottom: 0.0 }).show(ui, |ui| {
                    ui.set_width(ROOM);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    w.options(ui, t, &me, &name, nitro);
                });
            });

            // Close, in the window's corner.
            let x = Rect::from_min_size(pos2(full.right() - 44.0, full.top() + 8.0), vec2(36.0, 36.0));
            let resp = ui.interact(x, egui::Id::new("name_style_close"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            super::a11y(&resp, egui::WidgetType::Button, tr("Close"));
            if resp.hovered() {
                ui.painter().rect_filled(x, 8.0, t.bg_hover);
            }
            ui.painter().text(x.center(), Align2::CENTER_CENTER, icon::CLOSE, icon_font(14.0), if resp.hovered() { t.header_primary } else { t.interactive_normal });
            close |= resp.clicked();

            ui.painter().hline(foot.x_range(), foot.top(), Stroke::new(1.0_f32, t.border_subtle));
            let y = foot.center().y - 20.0;
            let style = w.style();
            let apply = Button::primary("Apply").enabled(style != worn);
            let aw = apply.measure(ui).max(120.0);
            let apply_at = Rect::from_min_size(pos2(foot.right() - PAD - aw, y), vec2(aw, 40.0));
            if apply.show_at(ui, t, apply_at, egui::Id::new("name_style_apply")).clicked() {
                picked = Some(style);
            }
            let surprise = Button::secondary("Surprise Me").size(Size::Md);
            let sw = surprise.measure(ui);
            let surprise_at = Rect::from_min_size(pos2(apply_at.left() - 8.0 - sw, y), vec2(sw, 40.0));
            if surprise.show_at(ui, t, surprise_at, egui::Id::new("name_style_surprise")).clicked() {
                w.surprise();
            }
            if worn.is_some() {
                let remove = Button::secondary("Remove Style").size(Size::Md);
                let rw = remove.measure(ui);
                if remove.show_at(ui, t, Rect::from_min_size(pos2(foot.left() + PAD, y), vec2(rw, 40.0)), egui::Id::new("name_style_remove")).clicked() {
                    picked = Some(None);
                }
            }
        });
        w.picker(ctx, t);
        close |= outside && !w.spent;
        if !ctx.input(|i| i.pointer.any_down()) {
            w.spent = false;
        }
        if let Some(style) = picked {
            self.profile_editor.draft.style = style;
            close = true;
        }
        if close {
            self.profile_editor.close_popup();
        } else {
            self.profile_editor.style_window = Some(w);
        }
    }

    /// The right half: your card, a message and your row in the DM list with
    /// `style`, on the profile as the draft has it. Returns you, and the name
    /// shown.
    fn name_style_preview(&mut self, ui: &mut Ui, t: &Theme, area: Rect, style: Option<&DisplayNameStyle>) -> (User, String) {
        let Some(mut shown) = self.profile_editor.preview.take() else { return Default::default() };
        let guild = self.profile_editor.guild;
        let mut me = shown.profile.user.clone();
        me.display_name_styles = style.cloned();
        let name = shown.profile.guild_member.as_ref().filter(|_| guild.is_some()).and_then(|m| m.nick.clone()).unwrap_or_else(|| crate::streamer::name(&me).into_owned());
        let color = shown.profile.accent_color().or_else(|| shown.profile.theme_colors().map(|c| c.0)).map_or(t.bg_secondary, rgb);
        let w = (area.width() - 2.0 * PAD).min(300.0);
        let left = area.center().x - w / 2.0;
        let card = Rect::from_min_size(pos2(left, area.top() + 52.0), vec2(w, 212.0));

        // The card's colours are read from the profile that's cached: for
        // these, that's the draft's (moved in and back out).
        let key = (me.id, guild);
        let saved = self.profiles.insert(key, Ok(std::mem::take(&mut shown.profile)));
        let (ct, ground, shapes) = (self.card_text_theme(me.id, guild), self.popout_background(me.id, guild), self.popout_shapes(card, me.id, guild));
        let drafted = match saved {
            Some(saved) => self.profiles.insert(key, saved),
            None => self.profiles.remove(&key),
        };
        if let Some(Ok(profile)) = drafted {
            shown.profile = profile;
        }

        ui.painter().add(shapes);
        let banner = card.shrink(2.0).with_max_y(card.top() + 100.0);
        let top = Rounding { nw: 6.0, ne: 6.0, sw: 0.0, se: 0.0 };
        ui.painter().rect_filled(banner, top, color);
        if let Some(url) = &shown.banner {
            super::paint_cover(ui, banner, &super::anim(url), top);
        }
        let av = Rect::from_min_size(card.min + vec2(16.0, 58.0), vec2(80.0, 80.0));
        ui.painter().circle_filled(av.center(), 46.0, ground);
        super::paint_avatar(ui, av, Some(super::anim(&shown.avatar)), &name);
        if let Some(uri) = &shown.decoration {
            egui::Image::new(uri.as_str()).paint_at(ui, av.expand(8.0));
        }
        super::paint_status_dot(ui, av.right_bottom() - vec2(12.0, 12.0), 8.0, self.store.dot_status(me.id), ground);
        let line = Rect::from_min_size(pos2(card.left() + 16.0, av.bottom() + 8.0), vec2(w - 32.0, 26.0));
        let time = name_motion::clock(ui.ctx(), egui::Id::new("name_style_card"), true);
        super::paint_styled_name(&ui.painter_at(line.expand(6.0)), line.left_center(), Align2::LEFT_CENTER, &name, bold_font(20.0), &me, ct.header_primary, time);
        let under = ui.painter_at(card).text(pos2(line.left(), line.bottom() + 12.0), Align2::LEFT_CENTER, &me.username, medium(14.0), ct.text_normal);
        let tag = me.server_tag();
        if let Some((tag, badge)) = &tag {
            super::paint_tag_chip(ui, &ui.painter_at(card), under.right() + 8.0, under.center().y, tag, badge.as_deref(), &ct);
        }

        // A message: servers show the font alone.
        let message = Rect::from_min_size(pos2(left, card.bottom() + 16.0), vec2(w, 68.0));
        ui.painter().rect(message, 8.0, t.bg_primary, Stroke::new(1.0_f32, t.border_subtle));
        let face = Rect::from_min_size(message.min + vec2(12.0, 14.0), vec2(40.0, 40.0));
        super::paint_avatar(ui, face, Some(shown.avatar.clone()), &name);
        let inside = ui.painter_at(message.shrink(4.0));
        let who = inside.text(pos2(face.right() + 12.0, message.top() + 23.0), Align2::LEFT_CENTER, &name, super::name_font(&me, medium(16.0)), t.header_primary);
        let at = crate::dates::format(&chrono::Local::now(), crate::dates::Format::Time);
        inside.text(pos2(who.right() + 8.0, message.top() + 24.0), Align2::LEFT_CENTER, at, medium(12.0), t.text_muted);
        inside.text(pos2(face.right() + 12.0, message.top() + 45.0), Align2::LEFT_CENTER, tr("does anyone read this?"), FontId::proportional(15.0), t.text_normal);

        // Your row in someone's DM list: it moves under the pointer.
        let row = Rect::from_min_size(pos2(left, message.bottom() + 8.0), vec2(w, 44.0));
        ui.painter().rect(row, 8.0, t.bg_secondary, Stroke::new(1.0_f32, t.border_subtle));
        let face = Rect::from_min_size(row.min + vec2(8.0, 6.0), vec2(32.0, 32.0));
        super::paint_avatar(ui, face, Some(shown.avatar.clone()), &name);
        let hovered = ui.interact(row, egui::Id::new("name_style_row"), Sense::hover()).hovered();
        let time = name_motion::clock(ui.ctx(), egui::Id::new("name_style_dm"), hovered);
        let who = super::paint_styled_name(&ui.painter_at(row.shrink(2.0)), pos2(face.right() + 12.0, row.center().y), Align2::LEFT_CENTER, &name, medium(16.0), &me, t.header_primary, time);
        if let Some((tag, badge)) = &tag {
            super::paint_tag_chip(ui, &ui.painter_at(row.shrink(4.0)), who.right() + 8.0, row.center().y, tag, badge.as_deref(), t);
        }

        let note = tr("Note: Display name colours and effects don't show in servers, only the font does. Styles can look different in other apps and themes.");
        let mut job = egui::text::LayoutJob::simple(note.to_string(), FontId::proportional(12.0), t.text_muted, w);
        job.wrap.max_rows = 4;
        let note = ui.painter().layout_job(job);
        let y = area.bottom() - 16.0 - note.size().y;
        if y > row.bottom() + 8.0 {
            ui.painter().galley(pos2(left, y), note, t.text_muted);
        }
        self.profile_editor.preview = Some(shown);
        (me, name)
    }
}
