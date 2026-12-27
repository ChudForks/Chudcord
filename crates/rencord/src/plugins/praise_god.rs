//! PraiseGod: in your DMs with one person, a button in the message box that
//! sends them one set message. (The button is the client's, `ui::praise_god`.)

use crate::{Category, Plugin, PluginMeta};
use discord::model::{channel_kind, Channel};

pub const ID: &str = "PraiseGod";

/// Whose DMs have the button, by username (not the display name, which anyone can take).
pub const USERNAME: &str = "3935";

/// What the button sends.
pub const MESSAGE: &str = "praise God, fuck Dorian";

pub struct PraiseGod;

impl Plugin for PraiseGod {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: ID,
            name: ID,
            description: "Adds a button to your DMs with 3935 that sends \"praise God, fuck Dorian\".",
            authors: &["Chudcord"],
            vencord_equivalent: None,
            default_enabled: false,
            category: Category::Chat,
        }
    }
}

/// Whether `channel` is your DM with them (a group they are in isn't).
pub fn shows_in(channel: &Channel) -> bool {
    channel.kind == channel_kind::DM && channel.recipients.iter().any(|u| !u.bot && u.username == USERNAME)
}
