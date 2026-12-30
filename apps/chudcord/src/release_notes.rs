//! What the "What's New" window (`ui::whats_new`) says about this version.
//!
//! Rewritten for every release, betas too, in the commit that raises the
//! version (a test fails until it is). Keep it short: the three to six changes
//! people will notice, one plain sentence each. Everything else, and who made
//! it, belongs in the release notes on GitHub, which the window links to.
//!
//! The texts go through `i18n::tr`: with an entry in `i18n/<locale>.json` they
//! are shown in that language, and in English without one.

/// The headings of Discord's change logs, each in its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // (Not every release has all of them.)
pub enum Kind {
    New,
    Improved,
    Fixed,
}

pub struct Section {
    pub kind: Kind,
    /// Where they are from, said after the heading: a version before this one
    /// that few people got. Empty for this version's own.
    pub from: &'static str,
    /// Each change: what it is, and a sentence about it.
    pub changes: &'static [(&'static str, &'static str)],
}

pub struct ReleaseNotes {
    /// The version they are for: with any other one running, nothing shows.
    pub version: &'static str,
    /// The release day: year, month, day.
    pub date: (i32, u32, u32),
    pub sections: &'static [Section],
}

pub const NOTES: ReleaseNotes = ReleaseNotes {
    version: "0.5.4",
    date: (2026, 12, 30),
    sections: &[
        Section {
            kind: Kind::Fixed,
            from: "",
            changes: &[
                ("No more crash while streaming.", "Chudcord could close in the middle of a stream when an NVIDIA graphics card's video encoder gave out."),
                ("Calm while your monitor sleeps.", "Chudcord switched its way of drawing many times a second while the screen was off. It no longer does."),
            ],
        },
        // (0.5.3 was out for a few hours only.)
        Section {
            kind: Kind::Fixed,
            from: "from 0.5.3",
            changes: &[
                ("No more blank window with the lid closed.", "Chudcord and its setup now show up over remote control apps like RustDesk while a laptop's lid is closed."),
                ("Menus show in front of playing videos.", "Right-click menus and tooltips no longer hide behind a playing YouTube video, and it keeps playing under them."),
            ],
        },
        Section {
            kind: Kind::Improved,
            from: "from 0.5.3, by RustCord",
            changes: &[
                ("A security update for your account.", "Chudcord writes to Discord like a browser, stays the same device after a restart, and asks for less."),
                ("Calls and streams.", "Sound survives unplugging a headset, Push to Mute works in any app, and streams zoom with the mouse wheel."),
                ("Missed messages, mentions and emoji.", "Messages missed while asleep appear, mentions work inside formatting, and emoji select like letters."),
            ],
        },
        Section {
            kind: Kind::New,
            from: "from 0.5.3, by RustCord",
            changes: &[
                ("Notifications you can answer.", "Reply, react or mark as read right from a Windows notification, which shows the sender's picture too."),
                ("More in the message box.", "/gif and /sticker search right there, and the PreviewMessage plugin shows a message before you send it."),
            ],
        },
    ],
};

#[cfg(test)]
mod tests {
    use super::*;

    /// A new version comes with its own notes.
    #[test]
    fn they_are_this_versions() {
        assert_eq!(NOTES.version, env!("CARGO_PKG_VERSION"), "write what's new in this version in release_notes.rs");
        let (year, month, day) = NOTES.date;
        assert!(chrono::NaiveDate::from_ymd_opt(year, month, day).is_some());
    }

    #[test]
    fn they_stay_short() {
        let changes = || NOTES.sections.iter().flat_map(|s| s.changes);
        let own = NOTES.sections.iter().filter(|s| s.from.is_empty()).flat_map(|s| s.changes).count();
        assert!((1..=7).contains(&own) && changes().count() <= 10, "only the most important changes");
        for (what, about) in changes() {
            assert!(!what.is_empty() && what.len() <= 50, "{what}");
            assert!(about.len() <= 120, "{about}");
        }
    }
}
