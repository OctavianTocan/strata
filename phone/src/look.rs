//! How things look: the colours, the letters, and the words for days and times.

use std::cell::Cell;
use std::sync::{Arc, LazyLock};

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, TimeZone};
use rune::{Color, Icon, TextStyle};

use crate::icons;
use crate::record::{Piece, Project, day_of};
use crate::store::Entry;

/// A soft ground, what is written on it, and the strong colour of a line or an icon without a ground.
#[derive(Clone, Copy)]
pub struct Tint {
    pub back: Color,
    pub on: Color,
    pub line: Color,
}

macro_rules! looks {
    ($($name:ident $light:expr, $dark:expr;)* => $($tint:ident $lights:expr, $darks:expr;)*) => {
        pub struct Look {
            pub dark: bool,
            $(pub $name: Color,)*
            $(pub $tint: Tint,)*
        }

        static LOOKS: LazyLock<[Look; 2]> = LazyLock::new(|| [
            Look { dark: false, $($name: $light,)* $($tint: tint($lights),)* },
            Look { dark: true, $($name: $dark,)* $($tint: tint($darks),)* },
        ]);
    };
}

fn rgb(value: u32) -> Color {
    Color::srgb(value)
}

fn tint([back, on, line]: [u32; 3]) -> Tint {
    Tint { back: rgb(back), on: rgb(on), line: rgb(line) }
}

const WHITE: Color = Color::WHITE;
const BLACK: Color = Color::BLACK;

looks! {
    // The backdrop behind everything, a page on it, and a card on the page.
    ground rgb(0xEEECE7), rgb(0x131311);
    panel rgb(0xFDFCF9), rgb(0x1B1B18);
    card WHITE, rgb(0x2B2824);
    // Titles, texts, and small things beside them.
    ink rgb(0x1C1B18), rgb(0xF4EFE6);
    soft rgb(0x57534D), rgb(0xACA69D);
    muted rgb(0x726D65), rgb(0x9B958C);
    // The one strong colour. It is `deep` while it is pressed.
    primary rgb(0xA6522C), rgb(0xE69870);
    deep rgb(0x7A3519), rgb(0xC87044);
    on_primary WHITE, rgb(0x3B1809);
    pale rgb(0xF7E7DC), rgb(0x5C250E);
    on_pale rgb(0x7A3519), rgb(0xFFDCC9);
    // Grounds of small things, and thin lines.
    fill rgb(0xF6F3ED), rgb(0x25221F);
    high rgb(0xEEECE7), rgb(0x2B2824);
    dent rgb(0xE7E4DD), rgb(0x38342F);
    line rgb(0xE3DFD7), rgb(0x38342F);
    edge rgb(0x8E887F), rgb(0x5E5951);
    // Glass and what is behind it.
    hairline WHITE.alpha(0.86), WHITE.alpha(0.14);
    rim WHITE.alpha(0.90), WHITE.alpha(0.26);
    dock rgb(0xE3DBCF).alpha(0.34), rgb(0x45413C).alpha(0.40);
    pill rgb(0xF7E6DB), rgb(0x7C4F38);
    pill_low rgb(0xE7CCBC), rgb(0x523121);
    find rgb(0xD88254), rgb(0xFFEBD8);
    find_mid rgb(0xA75B37), rgb(0xE79D77);
    find_low rgb(0x75341B), rgb(0xAE532B);
    on_find rgb(0xFFFFFF), rgb(0x2B1408);
    glow rgb(0x8A4A2A).alpha(0.30), rgb(0xE79D77).alpha(0.22);
    sheet WHITE.alpha(0.74), rgb(0x2F2B27).alpha(0.66);
    scrim BLACK.alpha(0.32), BLACK.alpha(0.56);
    lift rgb(0x38281C).alpha(0.12), BLACK.alpha(0.50);
    near rgb(0x1C1B18).alpha(0.07), BLACK.alpha(0.34);
    error rgb(0xBA1A1A), rgb(0xFFB4AB);
    on_error rgb(0xFFFFFF), rgb(0x690005);
    error_container rgb(0xFFEDEA), rgb(0x690005);
    second rgb(0xE7CCBC), rgb(0x463228);
    tertiary rgb(0x2E6135), rgb(0xB5DCB4);
    =>
    peach [0xF7E7DC, 0x6E2E14, 0xA6522C], [0x5C250E, 0xF7CEB5, 0xE69870];
    sage [0xD4ECCE, 0x204523, 0x3A7A3F], [0x294426, 0xC7ECC3, 0x8CCB8B];
    plum [0xEFEAFB, 0x3C2A6B, 0x6A52B3], [0x3C2A6B, 0xDFD4FA, 0xB9A4F0];
    amber [0xFCECD5, 0x8A5314, 0x8F6200], [0x4B3510, 0xF4D9A2, 0xE3B75B];
    teal [0xD5EFEA, 0x1F635B, 0x17766A], [0x17403B, 0xBCE9E1, 0x6FCBBD];
    sky [0xDCEAF9, 0x1F4E7E, 0x2C6DAE], [0x1D3C5A, 0xC1DDF8, 0x86BDF0];
    rose [0xFBE4E7, 0x932B45, 0xB5375A], [0x5B2130, 0xFAC9D2, 0xF09AAC];
    olive [0xECEFCB, 0x545C12, 0x6A7313], [0x3B4112, 0xDEE5A6, 0xC3CD6B];
    berry [0xF7E3F2, 0x7B2C69, 0x96397F], [0x4E2245, 0xF3C8E6, 0xE19AD0];
    stone [0xEEECE7, 0x5E5951, 0x6B665E], [0x38342F, 0xCFC8BE, 0xB5AFA5];
}

pub fn look(dark: bool) -> &'static Look {
    &LOOKS[dark as usize]
}

/// How many colours a project can have.
pub const COLORS: usize = 10;

/// The icon and the colours of a project, a piece of work, or a computer.
#[derive(Clone, Copy)]
pub struct Kind {
    pub icon: &'static Icon,
    pub tint: Tint,
    pub ink: Color,
}

impl Look {
    /// The color of what is told about something: quieter than its name, but still easy to read.
    pub fn said(&self) -> Color {
        self.ink.mix(self.soft, 0.6)
    }

    pub fn hue(&self, number: i32) -> Tint {
        [self.peach, self.sage, self.plum, self.amber, self.teal, self.sky, self.rose, self.olive, self.berry, self.stone][number.rem_euclid(COLORS as i32) as usize]
    }

    pub fn kind(&self, category: &str) -> Kind {
        let (icon, tint) = match category {
            "Coding" => return Kind { icon: &icons::CODE, tint: self.peach, ink: self.primary },
            "Work" => (&icons::WORK, self.peach),
            "Design" => (&icons::PALETTE, self.plum),
            "Writing" => (&icons::EDIT_NOTE, self.plum),
            "Research" => (&icons::TRAVEL_EXPLORE, self.sage),
            "Learning" => (&icons::SCHOOL, self.sage),
            "Communication" => (&icons::FORUM, self.teal),
            "Planning" => (&icons::CHECKLIST, self.teal),
            "Leisure" => (&icons::SPORTS_ESPORTS, self.amber),
            "Journal" => (&icons::MENU_BOOK, self.amber),
            "Idle" => (&icons::BEDTIME, self.stone),
            _ => (&icons::INVENTORY_2, self.stone),
        };
        Kind { icon, tint, ink: tint.on }
    }

    /// A project looks the same everywhere.
    pub fn project(&self, project: &Project) -> Kind {
        let tint = self.hue(project.color);
        Kind { icon: icons::project(&project.icon).unwrap_or(self.kind(&project.category).icon), tint, ink: tint.line }
    }

    /// A piece of work looks like its project, and grey without one.
    pub fn piece(&self, piece: &Piece) -> Kind {
        match &piece.project {
            Some(project) => self.project(project),
            None => Kind { icon: self.kind(&piece.category).icon, tint: self.stone, ink: self.stone.on },
        }
    }

    /// Whom a conversation was with. An app that runs several AIs says which ones ran, and another one stands for itself.
    pub fn ais(&self, entry: &Entry) -> Vec<Ai> {
        let names = match entry.ai.as_str() {
            "" if ["Codex", "Claude", "T3 Code"].contains(&entry.source.as_str()) => &entry.source,
            "" if crate::chat::of(entry).is_some() => return vec![Ai { name: entry.source.clone(), logo: &icons::FORUM, color: self.ink }],
            "" => return Vec::new(),
            ai => ai,
        };
        let named = |name: &str| match name {
            "codex" | "Codex" => ("Codex".into(), &icons::OPENAI, self.ink),
            "claudeAgent" | "Claude" => ("Claude".into(), &icons::CLAUDE, rgb(0xD97757)),
            "antigravity" => ("Antigravity".into(), &icons::GEMINI, rgb(0x4285F4)),
            "opencode" => ("OpenCode".into(), &icons::TERMINAL, self.ink),
            other => (capital(other), &icons::TERMINAL, self.ink),
        };
        names.split(',').map(named).map(|(name, logo, color)| Ai { name, logo, color }).collect()
    }
}

pub struct Ai {
    pub name: String,
    pub logo: &'static Icon,
    pub color: Color,
}

pub fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

// The letters. All figures are equally wide, so that times stand below each other.
const fn style(size: f32, line: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).lh(line).features("'tnum' 1")
}

pub const DISPLAY: TextStyle = style(45.0, 52.0, 600.0);
/// The heading of a page, and what stands beside it.
pub const HEAD: TextStyle = style(28.0, 36.0, 650.0);
pub const HEAD_SOFT: TextStyle = style(28.0, 36.0, 400.0);
pub const HEADLINE_LARGE: TextStyle = style(32.0, 40.0, 600.0);
pub const HEADLINE: TextStyle = style(24.0, 32.0, 600.0);
pub const TITLE_LARGE: TextStyle = style(22.0, 28.0, 600.0);
pub const TITLE: TextStyle = style(16.0, 24.0, 700.0);
pub const TITLE_SMALL: TextStyle = style(14.0, 20.0, 700.0);
/// The name of a sheet.
pub const SHEET: TextStyle = style(18.0, 24.0, 600.0);
pub const BODY_LARGE: TextStyle = style(16.0, 24.0, 400.0);
/// A message in a conversation.
pub const SAID: TextStyle = style(17.0, 25.0, 400.0);
pub const BODY: TextStyle = style(14.0, 20.0, 400.0);
pub const BODY_SMALL: TextStyle = style(12.0, 16.0, 400.0);
/// The name of a step: less than a title, more than what is told about it.
pub const STEP: TextStyle = style(14.0, 20.0, 500.0);
pub const LABEL_LARGE: TextStyle = style(14.0, 20.0, 600.0);
pub const LABEL: TextStyle = style(12.0, 16.0, 500.0);
pub const LABEL_STRONG: TextStyle = style(12.0, 16.0, 600.0);

thread_local! {
    /// Whether the phone counts to 24 hours.
    static FULL: Cell<bool> = const { Cell::new(true) };
}

pub fn count_to_24(full: bool) {
    FULL.set(full);
}

fn local(time: i64) -> DateTime<Local> {
    Local.timestamp_opt(time, 0).earliest().unwrap_or_default()
}

/// Words for a day. The parts of a short date stay on one line.
pub trait Dated: Copy {
    fn date(self) -> NaiveDate;

    /// "Thursday 18 December"
    fn title(self) -> String {
        self.date().format("%A %-d %B").to_string()
    }
    /// "Thursday"
    fn weekday(self) -> String {
        self.date().format("%A").to_string()
    }
    /// "18 December"
    fn dated(self) -> String {
        self.date().format("%-d\u{A0}%B").to_string()
    }
    /// "18 Dec"
    fn brief(self) -> String {
        self.date().format("%-d\u{A0}%b").to_string()
    }
    /// "Thu 18"
    fn slim(self) -> String {
        self.date().format("%a\u{A0}%-d").to_string()
    }
    /// "Thu 18 Dec"
    fn short(self) -> String {
        self.date().format("%a\u{A0}%-d\u{A0}%b").to_string()
    }
    /// "December", and with its year when that is another one.
    fn month_name(self, today: NaiveDate) -> String {
        self.date().format(if self.date().year() == today.year() { "%B" } else { "%B %Y" }).to_string()
    }
    /// "Yesterday, " or "Thu 18 Dec, " in front of a time that is not from today.
    fn before(self, today: NaiveDate) -> String {
        match self.date() {
            day if day == today => String::new(),
            day if Some(day) == today.pred_opt() => "Yesterday, ".into(),
            day => format!("{}, ", day.short()),
        }
    }
    /// "Today", "Yesterday" or "Thursday 18 December".
    fn near(self, today: NaiveDate) -> String {
        match self.date() {
            day if day == today => "Today".into(),
            day if Some(day) == today.pred_opt() => "Yesterday".into(),
            day => day.title(),
        }
    }
}

impl Dated for NaiveDate {
    fn date(self) -> NaiveDate {
        self
    }
}

/// "2:40 PM" or "14:40".
pub fn clock(time: i64) -> String {
    span(time, time)
}

/// "2:40 PM", "2:40 – 3:05 PM", "11:30 AM – 12:10 PM" or "14:40 – 15:05".
pub fn span(start: i64, end: i64) -> String {
    let (from, to) = (local(start), local(end));
    let write = |time: DateTime<Local>, pattern: &str| time.format(pattern).to_string();
    let same = write(from, "%H:%M") == write(to, "%H:%M");
    if FULL.get() {
        return if same { write(from, "%H:%M") } else { format!("{} – {}", write(from, "%H:%M"), write(to, "%H:%M")) };
    }
    if same {
        return write(from, "%-I:%M %p");
    }
    format!("{} – {}", write(from, if write(from, "%p") == write(to, "%p") { "%-I:%M" } else { "%-I:%M %p" }), write(to, "%-I:%M %p"))
}

/// "12 min ago", "3 hours ago", "on Sunday" or "on Thu 3 Dec".
pub fn ago(time: i64, now: i64) -> String {
    match (now - time) / 60 {
        ..1 => "just now".into(),
        minutes @ 1..60 => format!("{minutes} min ago"),
        60..120 => "1 hour ago".into(),
        minutes @ 120..1440 => format!("{} hours ago", minutes / 60),
        1440..8640 => format!("on {}", day_of(time).weekday()),
        _ => format!("on {}", day_of(time).short()),
    }
}

/// "12 min", "2 h" or "2 h 05".
pub fn duration(seconds: i64) -> String {
    match ((seconds + 30) / 60).max(1) {
        minutes @ ..60 => format!("{minutes}\u{A0}min"),
        minutes if minutes % 60 == 0 => format!("{}\u{A0}h", minutes / 60),
        minutes => format!("{}\u{A0}h\u{A0}{:02}", minutes / 60, minutes % 60),
    }
}

/// The days from the first to the last, newest first.
pub fn back(from: NaiveDate, to: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    std::iter::successors(Some(to), |day| day.checked_sub_days(Days::new(1))).take_while(move |day| *day >= from)
}

/// Several things in one short line, such as "Mac, Linux and 2 more".
pub fn listed(names: &[Arc<str>], most: usize) -> String {
    match names.len() {
        0..=1 => names.concat(),
        all if all <= most => format!("{} and {}", names[..all - 1].join(", "), names[all - 1]),
        all => format!("{} and {} more", names[..most - 1].join(", "), all - most + 1),
    }
}
