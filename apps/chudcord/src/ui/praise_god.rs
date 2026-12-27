//! The button of Rencord's PraiseGod in the message box.

use crate::app::Chudcord;
use crate::i18n::trf;
use discord::model::{Channel, Id};
use eframe::egui::{self, vec2, Color32, CursorIcon, Rect, Sense, Ui};
use rencord::plugins::praise_god as plugin;

impl Chudcord {
    /// Not while a message is being scheduled: this one goes at once.
    pub(super) fn praise_button_shown(&self, ch: Id, channel: &Channel) -> bool {
        self.rencord.enabled(plugin::ID).is_some() && plugin::shows_in(channel) && !self.compose.schedule.is_some_and(|(c, _)| c == ch)
    }

    /// The button, before the message box's others: 32 px, and 8 px after it.
    /// True when it was clicked.
    pub(super) fn praise_button(&self, ui: &mut Ui) -> bool {
        let (r, b) = ui.allocate_exact_size(vec2(32.0, 56.0), Sense::click());
        ui.add_space(8.0);
        let tint = if b.hovered() { Color32::WHITE } else { Color32::from_white_alpha(200) };
        egui::Image::new(crate::emoji::twemoji_url("\u{1F64F}")).tint(tint).paint_at(ui, Rect::from_center_size(r.center(), vec2(20.0, 20.0)));
        let label = trf("Send \"{message}\"", &[("message", &plugin::MESSAGE)]);
        super::a11y(&b, egui::WidgetType::Button, &label);
        b.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(label).clicked()
    }

    /// What you typed and the files in the box stay there.
    pub(super) fn send_praise(&mut self, ch: Id) {
        self.send_prepared(ch, plugin::MESSAGE.to_owned(), Some(Vec::new()), None);
    }
}
