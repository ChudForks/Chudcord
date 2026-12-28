//! Two parts of a profile: Discord's "In voice" card (the call someone is in,
//! with who else is there and "Join Voice"), and what a private one says.

use super::paint_avatar;
use crate::app::Chudcord;
use crate::style::{bold_font, icon, icon_font, overlay, Theme};
use discord::model::{channel_kind, Id};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui};

/// What was clicked on the card.
#[derive(Clone, Copy)]
pub(super) enum VoicePick {
    Join(Id),
    /// The channel's menu, opened here.
    Menu(Id, Pos2),
}

const CARD_H: f32 = 144.0;

impl Chudcord {
    /// The call `user` is in, for their profile: one you can see, theirs in
    /// `guild` first. As in Discord, not for someone who shows as offline
    /// or whose profile is private to you.
    fn profile_voice(&self, user: Id, guild: Option<Id>) -> Option<Id> {
        let channel = self.store.visible_voice_of(user, guild)?;
        let private = self.profile_for(user, guild).is_some_and(|p| p.private);
        // (Someone Chudcord has no status for isn't known to be offline.)
        let known = Some(user) == self.store.me_id() || self.store.presences.contains_key(&user);
        let offline = known && matches!(self.store.status_of(user), "offline" | "invisible");
        (!private && !offline).then_some(channel)
    }

    /// Discord's "In voice" card: `above` px down, 144 tall, 8 px padding: a
    /// 60 px picture of who's there, the channel and its server, "Join Voice".
    pub(super) fn profile_voice_card(&self, ui: &mut Ui, t: &Theme, user: Id, guild: Option<Id>, slot: u8, above: f32) -> Option<VoicePick> {
        let id = self.profile_voice(user, guild)?;
        let channel = self.store.channels.get(&id)?;
        let mut picked = None;
        ui.add_space(above);
        let (card, _) = ui.allocate_exact_size(vec2(ui.available_width(), CARD_H), Sense::hover());
        let key = egui::Id::new(("profile_voice", user.0, slot));
        ui.painter().rect_filled(card, 8.0, overlay(0.16));

        // "In voice ⓘ", the channel's menu at the right.
        let y = card.top() + 16.0;
        let head = ui.painter().text(pos2(card.left() + 8.0, y), Align2::LEFT_CENTER, crate::i18n::tr("In voice"), bold_font(12.0), t.header_primary);
        let info = Rect::from_center_size(pos2(head.right() + 11.0, y), vec2(14.0, 14.0));
        ui.painter().circle_filled(info.center(), 6.0, t.header_secondary);
        ui.painter().text(info.center(), Align2::CENTER_CENTER, "i", bold_font(9.0), if t.light { Color32::WHITE } else { Color32::BLACK });
        ui.interact(info.expand(2.0), key.with("info"), Sense::hover()).on_hover_text(crate::i18n::tr("Only people who can see this voice channel see this."));
        let more = Rect::from_center_size(pos2(card.right() - 20.0, y), vec2(24.0, 24.0));
        let resp = ui.interact(more, key.with("more"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        super::a11y(&resp, egui::WidgetType::Button, crate::i18n::tr("More"));
        super::paint_icon(ui.painter(), Rect::from_center_size(more.center(), vec2(16.0, 16.0)), icon::MORE, if resp.hovered() { t.header_primary } else { t.interactive_normal });
        if resp.on_hover_text(crate::i18n::tr("More")).clicked() {
            picked = Some(VoicePick::Menu(id, pos2(more.right() + 8.0, more.top())));
        }

        // Who's there: up to four faces, the fourth "+N" when there are more.
        let art = Rect::from_min_size(card.min + vec2(8.0, 32.0), vec2(60.0, 60.0));
        ui.painter().rect_filled(art, 8.0, overlay(0.2));
        let people = self.store.voice.get(&id).map(Vec::as_slice).unwrap_or_default();
        let faces = people.len().min(4);
        for (i, person) in people.iter().take(faces).enumerate() {
            let slot = face(art, i, faces);
            if i == 3 && people.len() > 4 {
                ui.painter().circle_filled(slot.center(), slot.width() / 2.0, overlay(0.3));
                ui.painter().text(slot.center(), Align2::CENTER_CENTER, format!("+{}", people.len() - 3), crate::style::medium(10.0), t.header_primary);
                break;
            }
            match self.store.users.get(person) {
                Some(u) => {
                    let u = self.store.user_in(u, channel.guild_id);
                    paint_avatar(ui, slot, Some(super::avatar_uri(&u, 32, false)), u.display_name());
                }
                None => {
                    ui.painter().circle_filled(slot.center(), slot.width() / 2.0, overlay(0.3));
                }
            }
        }
        ui.interact(art, key.with("people"), Sense::hover()).on_hover_ui(|ui| {
            for person in people.iter().take(20) {
                let name = self.store.nick_in(channel.guild_id, None, *person).or_else(|| self.store.users.get(person).map(|u| crate::streamer::name(u).into_owned()));
                if let Some(name) = name {
                    ui.label(name);
                }
            }
            if people.len() > 20 {
                ui.label(format!("+{}", people.len() - 20));
            }
        });

        // The channel, and the server it's in.
        let x = art.right() + 8.0;
        let room = card.right() - 8.0 - x;
        let glyph = if channel.kind == channel_kind::GUILD_STAGE_VOICE { icon::STAGE } else { icon::VOICE };
        let line = Rect::from_center_size(pos2(x + 7.0, art.center().y - 8.0), vec2(14.0, 14.0));
        ui.painter().text(line.center(), Align2::CENTER_CENTER, glyph, icon_font(14.0), t.header_primary);
        let name = super::media_viewer::elided(ui, &self.store.channel_name(id), bold_font(14.0), t.header_primary, room - 18.0);
        ui.painter().galley(pos2(x + 18.0, line.center().y - name.size().y / 2.0), name, t.header_primary);
        if let Some(server) = channel.guild_id.and_then(|g| self.store.guilds.get(&g)) {
            let text = crate::i18n::trf("in {server}", &[("server", &server.guild.name)]);
            let text = super::media_viewer::elided(ui, &text, FontId::proportional(12.0), t.text_normal, room);
            ui.painter().galley(pos2(x, art.center().y + 9.0 - text.size().y / 2.0), text, t.text_normal);
        }

        // Join Voice; in that call already, it opens the call.
        let button = Rect::from_min_max(pos2(card.left() + 8.0, card.bottom() - 40.0), card.max - vec2(8.0, 8.0));
        let inside = self.voice.as_ref().is_some_and(|v| v.channel == id);
        let refused = if inside { None } else { self.join_refused(id) };
        let label = if inside { "Open Call" } else { "Join Voice" };
        let sense = if refused.is_some() { Sense::hover() } else { Sense::click() };
        let resp = ui.interact(button, key.with("join"), sense);
        super::a11y(&resp, egui::WidgetType::Button, crate::i18n::tr(label));
        ui.painter().rect(button.shrink(0.5), 8.0, overlay(if resp.hovered() && refused.is_none() { 0.24 } else { 0.16 }), Stroke::new(1.0_f32, crate::style::rgba(151, 151, 159, 10)));
        let ink = if refused.is_some() { t.header_primary.gamma_multiply(0.5) } else { t.header_primary };
        ui.painter().text(button.center(), Align2::CENTER_CENTER, crate::i18n::tr(label), crate::style::medium(14.0), ink);
        match refused {
            Some(why) => {
                resp.on_hover_text(why);
            }
            None => {
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    picked = Some(VoicePick::Join(id));
                }
            }
        }
        picked
    }

    /// Does what was clicked. True when it took you to a call.
    pub(super) fn voice_picked(&mut self, pick: VoicePick) -> bool {
        match pick {
            VoicePick::Join(channel) => {
                self.join_voice(channel);
                true
            }
            VoicePick::Menu(channel, at) => {
                self.open_channel_menu(channel, at);
                false
            }
        }
    }
}

/// Where the `i`th of `n` faces goes in the 60 px picture: one alone is
/// larger, two side by side, more in a grid.
fn face(art: Rect, i: usize, n: usize) -> Rect {
    let (size, at) = match n {
        1 => (36.0, vec2(0.0, 0.0)),
        2 => (24.0, vec2(if i == 0 { -13.0 } else { 13.0 }, 0.0)),
        _ => (22.0, vec2(if i % 2 == 0 { -13.0 } else { 13.0 }, if i < 2 { -13.0 } else { 13.0 })),
    };
    Rect::from_center_size(art.center() + at, vec2(size, size))
}

/// How tall [`private_bar`] is.
pub(super) const PRIVATE_BAR: f32 = 40.0;

/// Discord's "🔒 Private Profile" bar across the top of a card `w` wide, over
/// the banner, for someone who doesn't share their full profile with you: a
/// 16 px lock and 14 px semibold, in the middle.
pub(super) fn private_bar(ui: &mut Ui, t: &Theme, w: f32) {
    // (The layout adds its own gap after it.)
    let gap = ui.spacing().item_spacing.y;
    let (r, resp) = ui.allocate_exact_size(vec2(w, PRIVATE_BAR - gap), Sense::hover());
    let y = r.top() + PRIVATE_BAR / 2.0;
    let text = ui.painter().layout_no_wrap(crate::i18n::tr("Private Profile").into(), bold_font(14.0), t.header_primary);
    let x = r.center().x - (16.0 + 6.0 + text.size().x) / 2.0;
    super::paint_icon(ui.painter(), Rect::from_min_size(pos2(x, y - 8.0), vec2(16.0, 16.0)), icon::LOCK, t.header_primary);
    ui.painter().galley(pos2(x + 22.0, y - text.size().y / 2.0), text, t.header_primary);
    super::a11y(&resp, egui::WidgetType::Label, crate::i18n::tr("Private Profile"));
}

/// What a private profile says of itself, for the box under the mutuals. As
/// Markdown, for its emoji; a name's own marks are escaped.
pub(super) fn private_text(name: &str) -> String {
    let mut plain = String::with_capacity(name.len());
    for c in name.chars() {
        if c.is_ascii_punctuation() {
            plain.push('\\');
        }
        plain.push(c);
    }
    crate::i18n::trf("{name}'s profile is private, so some info is hidden. Add them as a friend to see more.", &[("name", &plain)])
}
