//! The member list's "Activity": what people in the server played, listened
//! to and watched lately, above the members as in Discord. Three cards, and
//! the rest behind the heading's arrow.
//!
//! It comes from one feed for the whole account (`GET /content-inventory/users/@me`,
//! what Discord's client asks for), asked for only while a member list shows
//! it and no sooner than Discord says. Its answer is read once into a short
//! list ([`KEPT`]) and dropped; the pictures are the games' own icons, which
//! profiles already use.
//!
//! What shows is Discord's choice (its member list, read from the web app
//! 2026-12-28): nothing past its end date, songs only while they play, only
//! people who can see the channel, and only in servers that have the feed on
//! or fewer than 10,000 members, but not beside a forum; nothing with someone
//! whose DM you muted. An entry goes three days after it was first on screen,
//! by a record each device keeps for itself ([`Seen`]).

use super::{paint_avatar, paint_icon};
use crate::app::Chudcord;
use crate::style::{bold_font, icon, icon_font, overlay, Theme};
use discord::model::{Id, User};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Rounding, Sense, Stroke, Ui};
use serde_json::Value;
use std::time::{Duration, Instant};

/// The feed's `api()` tag; its answer goes to [`Chudcord::recent_activity_loaded`].
pub const TAG: &str = "feed:recent-activity";
/// Entries kept of the feed, in its order: the most recent, if it has more.
const KEPT: usize = 100;
/// Cards shown while the list is folded.
const SHOWN: usize = 3;
const DAY_MS: u64 = 86_400_000;
/// How long an entry shows, from when it was first on screen.
const SHOWS_MS: u64 = 3 * DAY_MS;
/// How long, and how many of them, the record remembers.
const REMEMBERS_MS: u64 = 30 * DAY_MS;
const REMEMBERS: usize = 2048;
/// A list has to be open this long to count as seen.
const LOOKED: Duration = Duration::from_secs(3);
/// Servers this big have no feed unless they turned it on.
const BIG_SERVER: u64 = 10_000;
const CARD_H: f32 = 70.0;
/// The cup before a week's sum (the icon font has none).
const TROPHY: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="#fff" fill-rule="evenodd" d="M7 2a1 1 0 0 0-1 1v1H3a1 1 0 0 0-1 1v2a5 5 0 0 0 4.6 4.98A6 6 0 0 0 11 15.9V19H8a1 1 0 0 0-1 1v1a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1v-1a1 1 0 0 0-1-1h-3v-3.1a6 6 0 0 0 4.4-3.92A5 5 0 0 0 22 7V5a1 1 0 0 0-1-1h-3V3a1 1 0 0 0-1-1H7ZM6 6H4v1a3 3 0 0 0 2 2.83V6Zm12 0v3.83A3 3 0 0 0 20 7V6h-2Z"/></svg>"##;

#[derive(Default)]
pub struct RecentActivity {
    entries: Vec<Entry>,
    /// When to ask again (None: not asked yet).
    next: Option<Instant>,
    /// Requests failed in a row.
    failures: u32,
    /// What Discord wants back with the next request.
    token: Option<String>,
    /// Discord tells this session when the feed is out of date, and the
    /// feed is asked for again this many milliseconds after that.
    stale_after: Option<u64>,
    /// The server whose whole list is unfolded.
    unfolded: Option<Id>,
    seen: Seen,
    /// The channel whose list is open, and since when.
    viewing: Option<(Id, Instant)>,
    /// When the feed's people were last asked about (who's in a server).
    asked: Option<Instant>,
}

/// When each entry was first on screen, kept in `activities-seen.json`.
///
/// The record starts empty, though Discord's app has long shown what was
/// around before it. So what was over for three days when the record began
/// is taken as seen, but for a server's last three in the feed: lists work
/// through it from the top, three at a time, so those are the ones Discord's
/// has come to. They get the record's first three days (compared with
/// Discord's in two channels of a server, 2026-12-28; see [`visible`]).
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Seen {
    /// When the record began (ms; 0: not loaded).
    started: u64,
    /// Entry → when it was first on screen (ms).
    first: std::collections::HashMap<u64, u64>,
}

impl Seen {
    fn path() -> Option<std::path::PathBuf> {
        Some(crate::paths::config_dir()?.join("activities-seen.json"))
    }

    /// The record from disk, or a new one. (The demo has one of its own.)
    fn load(now_ms: u64, demo: bool) -> Self {
        let text = Self::path().filter(|_| !demo).and_then(|p| std::fs::read_to_string(p).ok());
        let mut seen: Self = text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        seen.forget(now_ms);
        if seen.started == 0 {
            seen.started = now_ms;
            if !demo {
                seen.save();
            }
        }
        seen
    }

    fn save(&self) {
        let (Some(path), Ok(text)) = (Self::path(), serde_json::to_string(self)) else { return };
        if let Err(e) = std::fs::write(path, text) {
            log::warn!("recent activity: couldn't save what was seen: {e}");
        }
    }

    fn forget(&mut self, now_ms: u64) {
        self.first.retain(|_, at| at.saturating_add(REMEMBERS_MS) > now_ms);
        if self.first.len() > REMEMBERS {
            let mut times: Vec<u64> = self.first.values().copied().collect();
            times.sort_unstable();
            let oldest = times[times.len() - REMEMBERS];
            self.first.retain(|_, at| *at >= oldest);
        }
    }

    /// Whether `id` has had its three days on screen.
    fn over(&self, id: Id, now_ms: u64) -> bool {
        self.first.get(&id.0).is_some_and(|at| at.saturating_add(SHOWS_MS) < now_ms)
    }

    /// Whether `e` was over for three days when the record began (a sum of
    /// the week never was).
    fn early(&self, e: &Entry) -> bool {
        !e.live && e.week.is_none() && e.id.timestamp_ms().saturating_add(SHOWS_MS) < self.started
    }

    fn standing(&self, e: &Entry, now_ms: u64) -> Standing {
        Standing { early: self.early(e), shown: self.first.contains_key(&e.id.0), over: !e.live && self.over(e.id, now_ms) }
    }
}

/// How an entry stands with the record.
#[derive(Clone, Copy)]
struct Standing {
    /// From before the record.
    early: bool,
    /// On screen since then.
    shown: bool,
    /// It had its three days.
    over: bool,
}

/// Which of a server's entries, in the feed's order, still show. `young`:
/// the record is in its first three days.
fn visible(list: &[Standing], young: bool) -> impl Iterator<Item = bool> + '_ {
    let mut skip = list.iter().filter(|s| s.early).count().saturating_sub(SHOWN);
    list.iter().map(move |s| {
        let last = s.early && skip == 0;
        if s.early {
            skip = skip.saturating_sub(1);
        }
        !s.over && (!s.early || s.shown || last && young)
    })
}

/// One thing someone did.
struct Entry {
    /// Its time is when it happened.
    id: Id,
    /// Its place in Discord's feed.
    place: u32,
    author: Id,
    /// Who else was in it.
    others: Box<[Id]>,
    title: Box<str>,
    /// The game or app, for its icon.
    app: Option<Id>,
    /// A picture of its own (a song's cover).
    picture: Option<Box<str>>,
    glyph: &'static str,
    /// A song, which shows only while it plays.
    song: bool,
    /// Going on now, until `ends`.
    live: bool,
    /// When Discord stops showing it (ms; `u64::MAX`: no end given).
    ends: u64,
    /// The week's sum it stands for, shown in place of when it was.
    week: Option<Week>,
    new_player: bool,
    /// Days in a row (0: no streak).
    streak: u64,
    trending: bool,
    /// Back after a long break.
    returning: bool,
    /// Hours played in one go (0: not a marathon).
    marathon: u64,
}

/// 🏆 The artist or the game someone had on most this week.
enum Week {
    Tracks(u64),
    Hours(u64),
}

impl Entry {
    /// `content`: an entry as the feed (and a profile's outbox) has it, at
    /// `place` in it.
    fn parse(content: &Value, place: u32) -> Option<Self> {
        let extra = &content["extra"];
        let text = |v: &Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(Box::<str>::from);
        let app = Id::from_value(&extra["application_id"]);
        let kind = content["content_type"].as_u64()?;
        let traits = content["traits"].as_array().map(Vec::as_slice).unwrap_or_default();
        let of = |kind: u64| traits.iter().find(|t| t["type"].as_u64() == Some(kind));
        let time = |v: &Value| v.as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
        let hours = (of(2).and_then(|t| t["duration_seconds"].as_f64()).unwrap_or(0.0) / 3600.0).round() as u64;
        let mut week = None;
        let (title, picture, glyph) = match kind {
            // A game, and an app played inside Discord (Wordle).
            1 => (text(&extra["game_name"])?, None, icon::GAME_CONTROLLER),
            8 => (text(&extra["activity_name"]).or_else(|| text(&extra["game_name"]))?, None, icon::APPS),
            // The week's most played game, and most heard artist.
            3 => {
                week = Some(Week::Hours(hours));
                (text(&extra["game_name"])?, None, icon::GAME_CONTROLLER)
            }
            6 => {
                week = Some(Week::Tracks(of(12)?["count"].as_u64()?));
                (text(&extra["artist"]["name"])?, text(&extra["media"]["image_url"]), icon::MUSIC)
            }
            2 => {
                let from = discord::model::Activity { application_id: app, ..Default::default() };
                let picture = extra["media_assets_large_image"].as_str().and_then(|key| from.asset_url(key)).map(String::into_boxed_str);
                (text(&extra["media_title"])?, picture, icon::EYE)
            }
            5 => {
                let media = &extra["entries"][0]["media"];
                (text(&media["title"])?, text(&media["image_url"]), icon::MUSIC)
            }
            _ => return None,
        };
        let author = Id::from_value(&content["author_id"])?;
        Some(Self {
            id: Id::from_value(&content["id"])?,
            author,
            others: content["participants"].as_array().into_iter().flatten().filter_map(Id::from_value).filter(|u| *u != author).collect(),
            title,
            app,
            picture,
            glyph,
            place,
            song: kind == 5,
            live: of(3).and_then(|t| t["is_live"].as_bool()) == Some(true),
            ends: time(&content["expires_at"]).map_or(u64::MAX, |t| t.timestamp_millis().max(0) as u64),
            week,
            new_player: of(1).and_then(|t| t["first_time"].as_bool()) == Some(true),
            streak: of(8).and_then(|t| t["streak_count_days"].as_u64()).filter(|n| *n >= 3).unwrap_or(0),
            trending: of(9).and_then(|t| t["trending"].as_u64()).unwrap_or(0) > 0,
            returning: of(5).is_some_and(|t| t["resurrected_last_played"].is_string()),
            marathon: if of(6).and_then(|t| t["marathon"].as_bool()) == Some(true) { hours } else { 0 },
        })
    }
}

/// What was clicked in the section.
#[derive(Default)]
pub(super) struct Picked {
    pub open: Option<(User, egui::Pos2)>,
    pub menu: Option<(User, egui::Pos2)>,
    pub settings: bool,
    /// The heading's arrow: unfold the list, or fold it again.
    pub fold: bool,
    /// Entries on screen for the first time.
    pub shown: Vec<Id>,
}

impl Chudcord {
    /// Asks for the feed when it's due, and for who its people are in `gid`.
    /// Called while the member list is drawn, so a closed list asks nothing;
    /// nor is it asked for again while you're in another window.
    pub(super) fn want_recent_activity(&mut self, gid: Id, channel: Id) {
        if !self.has_recent_activity(gid, channel) {
            return;
        }
        let due = self.recent.next.is_none_or(|at| Instant::now() >= at && self.ctx.input(|i| i.focused));
        if due && !self.api_busy(TAG) {
            self.ask_recent_activity();
        }
        self.want_recent_people(gid);
    }

    /// Whether `channel`'s member list has the section, as Discord decides
    /// it: the server's own choice, else its size; never beside a forum.
    fn has_recent_activity(&self, gid: Id, channel: Id) -> bool {
        let Some(g) = self.store.guilds.get(&gid).filter(|_| self.prefs.recent_activity) else { return false };
        let has = |feature: &str| g.guild.features.as_ref().is_some_and(|f| f.iter().any(|x| x == feature));
        let on = has("ACTIVITY_FEED_ENABLED_BY_USER") || !has("ACTIVITY_FEED_DISABLED_BY_USER") && g.guild.member_count.is_none_or(|n| n < BIG_SERVER);
        on && self.store.channels.get(&channel).is_some_and(|c| c.kind != discord::model::channel_kind::GUILD_FORUM)
    }

    /// Who the feed's people are in `gid`, for those not known yet.
    fn want_recent_people(&mut self, gid: Id) {
        let known = |s: &crate::store::Store, e: &Entry| s.members.contains_key(&(gid, e.author)) || s.members_requested.contains(&(gid, e.author));
        let mut unknown: Vec<Id> = self.recent.entries.iter().filter(|e| !known(&self.store, e)).map(|e| e.author).collect();
        if !unknown.is_empty() {
            unknown.sort();
            unknown.dedup();
            self.recent.asked = Some(Instant::now());
            self.store.members_requested.extend(unknown.iter().map(|u| (gid, *u)));
            self.backend.send(crate::backend::Command::RequestMembers { guild: gid, users: unknown, presences: false });
        }
    }

    fn ask_recent_activity(&mut self) {
        let mut path = String::from("/content-inventory/users/@me?");
        if let Some(token) = &self.recent.token {
            path.push_str("refresh_token=");
            path.extend(url::form_urlencoded::byte_serialize(token.as_bytes()));
            path.push('&');
        }
        path.push_str("for_game_profile=false&feature=inbox");
        self.api(TAG, reqwest::Method::GET, path, None);
    }

    /// The feed arrived: keep what the cards need, let the rest go.
    pub(crate) fn recent_activity_loaded(&mut self, result: Result<Value, String>) {
        if !self.prefs.recent_activity {
            return;
        }
        const MINUTE: u64 = 60_000;
        let feed = match result {
            Ok(feed) => feed,
            Err(e) => {
                log::warn!("recent activity: {e}");
                self.recent.failures += 1;
                // (1, 2, 4 … 32 minutes.)
                self.recent.next = Some(Instant::now() + Duration::from_millis(MINUTE << (self.recent.failures - 1).min(5)));
                return;
            }
        };
        let list = feed["entries"].as_array().map(Vec::as_slice).unwrap_or_default();
        let mut entries: Vec<Entry> = list.iter().zip(0..).filter_map(|(e, place)| Entry::parse(&e["content"], place)).collect();
        if entries.len() > KEPT {
            // (What's going on now is the most recent there is.)
            entries.sort_by_key(|e| std::cmp::Reverse((e.live, e.id.0)));
            entries.truncate(KEPT);
            entries.sort_by_key(|e| e.place);
        }
        entries.shrink_to_fit();
        self.recent.entries = entries;
        if self.recent.seen.started == 0 {
            self.recent.seen = Seen::load(crate::app::now_ms(), self.demo);
        }
        self.recent.token = feed["refresh_token"].as_str().map(str::to_string);
        self.recent.stale_after = feed["refresh_stale_inbox_after_ms"].as_u64();
        self.recent.failures = 0;
        // When Discord says to; never within 5 minutes, and once an hour when
        // it would rather say so itself (CONTENT_INVENTORY_INBOX_STALE).
        let expires = feed["expired_at"].as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|t| (t.timestamp_millis() - chrono::Utc::now().timestamp_millis()).max(0) as u64);
        let wait = feed["wait_ms_until_next_fetch"].as_u64().or(expires).unwrap_or(15 * MINUTE);
        let least = if self.recent.stale_after.is_some() { 60 * MINUTE } else { 5 * MINUTE };
        self.recent.next = Some(Instant::now() + Duration::from_millis(wait.clamp(least, 24 * 60 * MINUTE)));
    }

    /// CONTENT_INVENTORY_INBOX_STALE: there's something new in the feed.
    pub(crate) fn recent_activity_stale(&mut self, event: &Value) {
        let Some(after) = self.recent.stale_after else { return };
        let at = Instant::now() + Duration::from_millis(event["refresh_after_ms"].as_u64().unwrap_or(after));
        self.recent.next = Some(self.recent.next.map_or(at, |next| next.min(at)));
    }

    /// Appearance → Layout's switch. Off, nothing of it is kept or asked for.
    pub(super) fn set_recent_activity(&mut self, on: bool) {
        self.prefs.recent_activity = on;
        self.recent = Default::default();
        self.save_prefs();
    }

    pub(super) fn fold_recent_activity(&mut self, gid: Id) {
        self.recent.unfolded = if self.recent.unfolded == Some(gid) { None } else { Some(gid) };
    }

    /// After the list beside `channel` was drawn: what was on screen in it is
    /// seen from now on.
    pub(super) fn recent_activity_seen(&mut self, channel: Id, shown: Vec<Id>) {
        if self.recent.viewing.is_none_or(|(c, _)| c != channel) {
            self.recent.viewing = Some((channel, Instant::now()));
        }
        if shown.is_empty() {
            return;
        }
        let now = crate::app::now_ms();
        let seen = &mut self.recent.seen;
        for id in shown {
            seen.first.entry(id.0).or_insert(now);
        }
        seen.forget(now);
        if !self.demo {
            self.recent.seen.save();
        }
    }

    /// What people who can see `channel` did, in the order of Discord's feed.
    fn recent_beside(&self, gid: Id, channel: Id, now_ms: u64) -> Vec<(&Entry, &User)> {
        let Some(ch) = self.store.channels.get(&channel) else { return Vec::new() };
        let muted: Vec<Id> = self
            .store
            .channels
            .private()
            .filter(|c| c.kind == discord::model::channel_kind::DM && self.store.channel_muted(c.id))
            .filter_map(|c| c.recipients.first().map(|u| u.id))
            .collect();
        // Everyone's in the server first: which are still to show is the
        // server's matter, who can see this channel comes after.
        let mut list: Vec<(&Entry, &User)> = Vec::new();
        for e in &self.recent.entries {
            let unwanted = self.store.relationships.get(&e.author).is_some_and(|r| r.kind == 2 || r.user_ignored)
                || muted.contains(&e.author)
                || e.others.iter().any(|u| muted.contains(u));
            // (Nobody offline is still playing, nor anyone whose status isn't
            // known: Discord takes them for offline.)
            let gone = e.live && self.store.status_of(e.author) == "offline";
            let silent = e.song && !(e.live && self.store.activities_of(e.author).iter().any(|a| a.kind == 2));
            if unwanted || gone || silent || e.ends <= now_ms || !self.store.members.contains_key(&(gid, e.author)) || list.iter().any(|(s, _)| s.author == e.author && s.title == e.title) {
                continue;
            }
            if let Some(user) = self.store.users.get(&e.author) {
                list.push((e, user));
            }
        }
        let seen = &self.recent.seen;
        let standings: Vec<Standing> = list.iter().map(|(e, _)| seen.standing(e, now_ms)).collect();
        let young = now_ms < seen.started.saturating_add(SHOWS_MS);
        // (Asked once a person: the same few did most of it.)
        let mut asked: Vec<(Id, bool)> = Vec::new();
        list.into_iter()
            .zip(visible(&standings, young))
            .filter_map(|(entry, shows)| shows.then_some(entry))
            .filter(|(e, _)| {
                asked.iter().find(|(u, _)| *u == e.author).map(|(_, sees)| *sees).unwrap_or_else(|| {
                    let sees = self.store.member_sees(e.author, ch);
                    asked.push((e.author, sees));
                    sees
                })
            })
            .collect()
    }

    /// "Activity — 12 ⚙ ›" and its cards, at the top of `channel`'s member list.
    pub(super) fn recent_activity_section(&self, ui: &mut Ui, t: &Theme, gid: Id, channel: Id) -> Picked {
        let mut picked = Picked::default();
        if self.recent.entries.is_empty() || !self.has_recent_activity(gid, channel) {
            return picked;
        }
        let now = chrono::Utc::now();
        let all = self.recent_beside(gid, channel, now.timestamp_millis().max(0) as u64);
        if all.is_empty() {
            return picked;
        }
        // The heading, as the member groups have theirs. With more than the
        // folded list shows it is a button, an arrow at its end.
        ui.add_space(20.0);
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
        let unfolded = self.recent.unfolded == Some(gid);
        let mut ink = t.channel_default;
        if all.len() > SHOWN {
            // (Room below it, none above: the list's grip is there, and a
            // pressed button shrinks what is drawn inside it.)
            let resp = ui.interact(head.with_max_y(head.bottom() + 6.0), egui::Id::new("recent_activity_fold"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            super::a11y(&resp, egui::WidgetType::Button, crate::i18n::tr("Activity"));
            if resp.hovered() {
                ink = t.interactive_hover;
            }
            let arrow = pos2(head.right() - 20.0, head.center().y);
            ui.painter().text(arrow, Align2::CENTER_CENTER, if unfolded { icon::CHEVRON_DOWN } else { icon::CHEVRON }, icon_font(12.0), ink);
            picked.fold = resp.clicked();
        }
        let title = ui.painter().text(pos2(head.left() + 16.0, head.center().y), Align2::LEFT_CENTER, format!("{} — {}", crate::i18n::tr("Activity"), all.len()), crate::style::medium(14.0), ink);
        let gear = Rect::from_center_size(pos2(title.right() + 14.0, head.center().y), vec2(16.0, 16.0));
        let resp = ui.interact(gear, egui::Id::new("recent_activity_settings"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        super::a11y(&resp, egui::WidgetType::Button, crate::i18n::tr("Settings"));
        paint_icon(ui.painter(), Rect::from_center_size(gear.center(), vec2(14.0, 14.0)), icon::SETTINGS, if resp.hovered() { t.interactive_hover } else { t.channel_default });
        picked.settings = resp.on_hover_text(crate::i18n::tr("Settings")).clicked();
        ui.add_space(10.0);

        let shown = if unfolded { all.len() } else { all.len().min(SHOWN) };
        // (Not while who's in the server is still being answered: a list with
        // people missing has others in it.)
        let looked = self.recent.viewing.is_some_and(|(c, since)| c == channel && since.elapsed() >= LOOKED) && self.recent.asked.is_none_or(|at| at.elapsed() >= LOOKED) && ui.input(|i| i.focused);
        for (entry, user) in &all[..shown] {
            let top = ui.cursor().min;
            if looked && !self.recent.seen.first.contains_key(&entry.id.0) && ui.is_rect_visible(Rect::from_min_size(top, vec2(1.0, CARD_H))) {
                picked.shown.push(entry.id);
            }
            self.recent_card(ui, t, gid, entry, user, now, &mut picked);
            ui.add_space(8.0);
        }
        picked
    }

    /// A card: who (16 px picture, their name as the list has it), what in
    /// 14 px semibold, a 12 px line of when and what's notable, and the
    /// game's 48 px picture at the right.
    #[allow(clippy::too_many_arguments)]
    fn recent_card(&self, ui: &mut Ui, t: &Theme, gid: Id, e: &Entry, person: &User, now: chrono::DateTime<chrono::Utc>, picked: &mut Picked) {
        let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), CARD_H), Sense::click());
        if !ui.is_rect_visible(row) {
            return;
        }
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let card = row.shrink2(vec2(8.0, 0.0));
        ui.painter().rect(card.shrink(0.5), 8.0, overlay(if resp.hovered() { 0.12 } else { 0.05 }), Stroke::new(1.0_f32, t.border_subtle));

        let art = Rect::from_min_size(pos2(card.right() - 58.0, card.center().y - 24.0), vec2(48.0, 48.0));
        let known = e.app.and_then(|a| self.apps.get(&a));
        if let Some(app) = e.app.filter(|_| known.is_none()) {
            self.apps_wanted.borrow_mut().insert(app);
        }
        match e.picture.as_deref().map(String::from).or_else(|| known.and_then(|a| a.icon_url())) {
            Some(url) => super::paint_cover(ui, art, &url, Rounding::same(8.0)),
            None => {
                ui.painter().rect_filled(art, 8.0, overlay(0.12));
                paint_icon(ui.painter(), Rect::from_center_size(art.center(), vec2(24.0, 24.0)), e.glyph, t.interactive_normal);
            }
        }

        let x = card.left() + 8.0;
        let painter = ui.painter().with_clip_rect(Rect::from_min_max(card.min, pos2(art.left() - 8.0, card.bottom())).intersect(ui.clip_rect()));
        let width = art.left() - 8.0 - x;

        // Who.
        let user = self.store.user_in(person, Some(gid));
        let avatar = Rect::from_min_size(pos2(x, card.top() + 9.0), vec2(16.0, 16.0));
        let name = self.store.nick_in(Some(gid), None, user.id).unwrap_or_else(|| crate::streamer::name(&user).into_owned());
        paint_avatar(ui, avatar, Some(super::avatar_uri(&user, 32, false)), &name);
        let colour = (super::ROLE_COLORS.load(std::sync::atomic::Ordering::Relaxed) == 0)
            .then(|| self.store.role_color(Some(gid), &self.store.members.get(&(gid, user.id))?.roles))
            .flatten()
            .map_or(t.interactive_normal, crate::style::rgb);
        // (A long name ends in "…", as in the list below.)
        let fits = super::media_viewer::elided(ui, &name, super::name_font(&user, crate::style::medium(14.0)), colour, width - 22.0);
        let glyphs = fits.rows.first().map_or(0, |row| row.glyphs.len());
        let short = fits.elided.then(|| name.chars().take(glyphs.saturating_sub(1)).chain(['…']).collect::<String>());
        super::paint_styled_name(&painter, pos2(avatar.right() + 6.0, avatar.center().y), Align2::LEFT_CENTER, short.as_deref().unwrap_or(&name), crate::style::medium(14.0), &user, colour, None);

        // What.
        let title = super::media_viewer::elided(ui, &e.title, bold_font(14.0), t.header_primary, width);
        painter.galley(pos2(x, card.top() + 37.0 - title.size().y / 2.0), title, t.header_primary);

        // When, and what's notable while there's room for it.
        let y = card.top() + 55.0;
        let mut at = x;
        // (Its icon in `mark`, its text in `colour`; no glyph is "Returning"'s arrow.)
        let mut piece = |glyph: Option<&str>, text: &str, mark: Color32, colour: Color32| {
            let text = painter.layout_no_wrap(text.to_string(), FontId::proportional(12.0), colour);
            let end = at + 16.0 + text.size().x;
            if at > x && end > x + width {
                return;
            }
            let slot = Rect::from_min_size(pos2(at, y - 6.0), vec2(12.0, 12.0));
            match glyph {
                Some(TROPHY) => egui::Image::new(egui::ImageSource::Bytes { uri: "bytes://trophy.svg".into(), bytes: egui::load::Bytes::Static(TROPHY.as_bytes()) }).tint(mark).paint_at(ui, slot),
                Some(g) => {
                    painter.text(slot.center(), Align2::CENTER_CENTER, g, icon_font(12.0), mark);
                }
                None => super::profile::paint_return_icon(&painter, slot, mark),
            }
            painter.galley(pos2(at + 16.0, y - text.size().y / 2.0), text, colour);
            at = end + 10.0;
        };
        let since = (now.timestamp_millis() - e.id.timestamp_ms() as i64).max(0) / 1000;
        let (muted, green) = (t.text_muted, super::status_color("online"));
        if let Some(week) = &e.week {
            let text = match week {
                Week::Tracks(count) => crate::i18n::trf("{count} tracks this week", &[("count", count)]),
                Week::Hours(hours) => crate::i18n::trf("Most played: {hours}h", &[("hours", hours)]),
            };
            piece(Some(TROPHY), &text, muted, muted);
        } else if e.live {
            let mins = (since / 60).max(1);
            let text = if mins >= 60 { crate::i18n::trf("for {hours}h {minutes}m", &[("hours", &(mins / 60)), ("minutes", &(mins % 60))]) } else { crate::i18n::trf("for {minutes}m", &[("minutes", &mins)]) };
            piece(Some(e.glyph), &text, green, green);
        } else {
            piece(Some(e.glyph), &super::profile::ago(since).0, muted, muted);
        }
        // (In Discord's order, a sum of the week's having none of them.)
        if e.week.is_none() {
            if e.new_player {
                piece(Some(icon::SPROUT), crate::i18n::tr("New Player"), green, muted);
            }
            // (A streak shows for two days after the last time.)
            if e.streak > 0 && since <= 48 * 3600 {
                piece(Some(icon::BOLT), &crate::i18n::trf("{n}x Streak", &[("n", &e.streak)]), muted, muted);
            }
            if e.trending {
                piece(Some(icon::FLAME), crate::i18n::tr("Trending"), muted, muted);
            }
            if e.returning {
                piece(None, crate::i18n::tr("Returning"), muted, muted);
            }
            if e.marathon > 0 {
                piece(Some(icon::BOLT), &crate::i18n::trf("{hours}h Marathon", &[("hours", &e.marathon)]), muted, muted);
            }
        }

        super::a11y(&resp, egui::WidgetType::Button, format!("{name}: {}", e.title));
        if resp.clicked() {
            picked.open = Some((person.clone(), row.left_top()));
        }
        if resp.secondary_clicked() {
            picked.menu = Some((person.clone(), resp.interact_pointer_pos().unwrap_or(row.center())));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_servers_last_three_from_before_the_record_show_in_its_first_days() {
        let new = Standing { early: false, shown: false, over: false };
        let early = Standing { early: true, ..new };
        let shows = |list: &[Standing], young: bool| visible(list, young).zip(0..).filter_map(|(shows, i)| shows.then_some(i)).collect::<Vec<usize>>();
        let list = [new, early, early, new, early, new, early, early];
        assert_eq!(shows(&list, true), [0, 3, 4, 5, 6, 7]);
        assert_eq!(shows(&list, false), [0, 3, 5]);
        // On screen since: it keeps its own three days.
        let shown = Standing { shown: true, ..early };
        assert_eq!(shows(&[early, new, shown], false), [1, 2]);
        assert_eq!(shows(&[early, new, Standing { over: true, ..shown }], true), [0, 1]);
    }

    #[test]
    fn an_entry_goes_three_days_after_it_was_first_shown() {
        let now = 100 * DAY_MS;
        let mut seen = Seen { started: now - 50 * DAY_MS, ..Default::default() };
        seen.first.extend([(1, now - 4 * DAY_MS), (2, now - DAY_MS), (3, now - 31 * DAY_MS)]);
        assert!(seen.over(Id(1), now) && !seen.over(Id(2), now) && !seen.over(Id(4), now));
        seen.forget(now);
        assert_eq!(seen.first.len(), 2);
    }

    #[test]
    fn entries_are_read_from_the_feed() {
        let game = Entry::parse(&json!({
            "id": "1400000000000000000", "author_id": "7", "content_type": 1,
            "traits": [{ "type": 8, "streak_count_days": 16 }, { "type": 9, "trending": 1 }],
            "extra": { "type": "played_game_extra", "game_name": "Path of Exile 2", "application_id": "42" },
        }), 0)
        .unwrap();
        assert_eq!((&*game.title, game.author, game.app), ("Path of Exile 2", Id(7), Some(Id(42))));
        assert!((game.streak, game.trending, game.new_player) == (16, true, false));
        assert!(!game.live && game.ends == u64::MAX);

        let live = Entry::parse(&json!({
            "id": "1", "author_id": "7", "content_type": 1, "expires_at": "2026-01-01T00:00:00+00:00",
            "traits": [{ "type": 3, "is_live": true }], "extra": { "game_name": "Warframe" },
        }), 1)
        .unwrap();
        assert!(live.live && live.ends == 1_767_225_600_000);

        let artist = Entry::parse(&json!({
            "id": "1", "author_id": "7", "content_type": 6, "traits": [{ "type": 12, "count": 7 }],
            "extra": { "artist": { "name": "wither" }, "media": { "image_url": "https://i.scdn.co/image/a" } },
        }), 2)
        .unwrap();
        assert!(&*artist.title == "wither" && matches!(artist.week, Some(Week::Tracks(7))));

        // A kind Chudcord doesn't draw, and one without a name.
        assert!(Entry::parse(&json!({ "id": "1", "author_id": "7", "content_type": 7, "extra": {} }), 0).is_none());
        assert!(Entry::parse(&json!({ "id": "1", "author_id": "7", "content_type": 1, "extra": {} }), 0).is_none());
    }
}
