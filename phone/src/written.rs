//! What an AI has written, with its headings, lists, boxes of code and tables.

use std::cell::Cell;
use std::ops::Range;

use rune::text::measure;
use rune::{Color, El, Link, Span, TextStyle, Tx, col, el, icon, rich, row, text};
use rune_markdown::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::feel::Feel;
use crate::icons;
use crate::look::{self, Look};
use crate::state::State;

const CODE: TextStyle = TextStyle::new(13.5, 400.0).lh(20.0).mono();

/// A message the way it was meant to look.
pub fn written(look: &'static Look, said: &str, marks: &Marks) -> El {
    col().w_full().gap(14.0).children(blocks(look, marks, &mut read(said)))
}

fn read(said: &str) -> impl Iterator<Item = Event<'_>> {
    Parser::new_ext(said, Options::ENABLE_TABLES.union(Options::ENABLE_STRIKETHROUGH).union(Options::ENABLE_TASKLISTS))
}

/// The bare words of a message, line by line, in the order in which they are shown.
pub fn plain(said: &str) -> String {
    let mut all = String::new();
    for event in read(said) {
        match event {
            Event::Text(said) | Event::Code(said) => all.push_str(&said),
            Event::Start(Tag::Strong | Tag::Emphasis | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. })
            | Event::End(TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image) => {}
            _ => all.push('\n'),
        }
    }
    all
}

/// What is looked for in a message, and which of the places is the one shown.
#[derive(Default)]
pub struct Marks {
    words: String,
    now: Option<usize>,
    seen: Cell<usize>,
}

impl Marks {
    pub fn new(words: &str, now: Option<usize>) -> Self {
        Self { words: words.trim().to_lowercase(), now, seen: Cell::default() }
    }

    /// Colours every place in the next line.
    pub fn on(&self, said: &str) -> Vec<Span> {
        let mark = |(start, end)| {
            let n = self.seen.replace(self.seen.get() + 1);
            let span = Span::new(start, end);
            if self.now == Some(n) { span.bg(Color::srgb(0xFFA733), 1.0).color(Color::srgb(0x241A04)) } else { span.bg(Color::srgb(0xFFC83D).alpha(0.42), 1.0) }
        };
        places(said, &self.words).into_iter().map(mark).collect()
    }
}

/// Where some words stand in a text, in capitals or not.
pub fn places(said: &str, words: &str) -> Vec<(usize, usize)> {
    if words.is_empty() {
        return Vec::new();
    }
    let (mut low, mut at) = (String::with_capacity(said.len()), Vec::with_capacity(said.len() + 1));
    for (i, letter) in said.char_indices() {
        for small in letter.to_lowercase() {
            at.extend(std::iter::repeat_n(i, small.len_utf8()));
            low.push(small);
        }
    }
    at.push(said.len());
    low.match_indices(words).map(|(i, found)| (at[i], at[i + found.len()])).collect()
}

/// The words of a line, with what is bold, slanted, linked or code in them.
#[derive(Default)]
struct Words {
    text: String,
    spans: Vec<Span>,
    bold: usize,
    slant: usize,
    link: Option<String>,
    links: Vec<Link>,
}

/// The web addresses written out in a text.
fn addresses(said: &str) -> Vec<Range<usize>> {
    let starts = said.match_indices("http").map(|(i, _)| i).filter(|i| web(&said[*i..]));
    let whole = starts.map(|i| {
        let rest = &said[i..];
        let end = rest.find(|c: char| c.is_whitespace() || "<>\"`".contains(c)).unwrap_or(rest.len());
        i..i + rest[..end].trim_end_matches(|c| ".,;:!?)]'*".contains(c)).len()
    });
    whole.collect()
}

fn web(address: &str) -> bool {
    address.starts_with("https://") || address.starts_with("http://")
}

/// Its addresses open in the browser.
fn linked(line: El, links: Vec<Link>) -> El {
    if links.is_empty() {
        return line;
    }
    links.into_iter().fold(line, El::link).on_link(|_: &mut State, to: &str, tx: &mut Tx| _ = tx.open_url(to))
}

/// Words as somebody typed them.
pub fn typed(look: &Look, said: &str, marks: &Marks, most: f32) -> (El, f32) {
    let mut wide = 0.0f32;
    let all = runs(said).into_iter().map(|(quote, words)| {
        let (font, color, inset) = if quote { (look::BODY, look.said(), 13.0) } else { (look::SAID, look.ink, 0.0) };
        // The paragraphs of a quote stand closer together than two quotes do.
        let parts: Vec<_> = if quote { words.split("\n\n").map(str::trim).filter(|part| !part.is_empty()).collect() } else { vec![&*words] };
        for part in &parts {
            wide = wide.max(measure(part, &[], font, Some(most - inset)).0.ceil() + inset + 1.0);
        }
        let line = quote.then(|| el().w(3.0).self_stretch().radius(1.5).fill(look.ink.alpha(0.18)));
        let parts = parts.into_iter().map(|part| tapped(part, font, color, marks).w_full().wrap_anywhere());
        row().w_full().gap(10.0).children(line).child(col().grow(1.0).shrink().min_w(0.0).gap(6.0).children(parts))
    });
    let all: Vec<_> = all.collect();
    // One long word, like a web address, can measure wider than there's room for.
    (col().w_full().gap(12.0).children(all), wide.min(most))
}

/// Quoted lines and the person's own, each run of them together.
pub fn runs(said: &str) -> Vec<(bool, String)> {
    let mut all: Vec<(bool, String)> = Vec::new();
    for line in said.lines() {
        let quoted = line.strip_prefix('>');
        let words = quoted.map_or(line, |words| words.strip_prefix(' ').unwrap_or(words));
        match all.last_mut() {
            Some((quote, run)) if *quote == quoted.is_some() => *run = format!("{run}\n{words}"),
            _ => all.push((quoted.is_some(), words.to_string())),
        }
    }
    all.into_iter().map(|(quote, run)| (quote, run.trim().to_string())).filter(|(_, run)| !run.is_empty()).collect()
}

fn tapped(said: &str, font: TextStyle, color: Color, marks: &Marks) -> El {
    let at = addresses(said);
    let mut spans: Vec<_> = at.iter().map(|at| Span::new(at.start, at.end).underline(color.alpha(0.5))).collect();
    spans.extend(marks.on(said));
    linked(rich(said, spans).font(font).color(color), at.into_iter().map(|at| Link::new(at.clone(), &said[at])).collect())
}

impl Words {
    fn put(&mut self, look: &Look, said: &str, code: bool) {
        let start = self.text.len();
        self.text.push_str(said);
        let to_there = |span: Span| span.color(look.primary).underline(look.primary.alpha(0.4));
        if let Some(to) = &self.link {
            if web(to) {
                self.links.push(Link::new(start..self.text.len(), to));
            }
        } else if !code {
            for at in addresses(said) {
                self.spans.push(to_there(Span::new(start + at.start, start + at.end)));
                self.links.push(Link::new(start + at.start..start + at.end, &said[at]));
            }
        }
        if !code && self.link.is_none() && self.bold + self.slant == 0 {
            return;
        }
        let mut span = Span::new(start, self.text.len());
        if self.bold > 0 {
            span = span.bold();
        }
        if self.slant > 0 {
            span = span.italic();
        }
        if self.link.is_some() {
            span = to_there(span);
        }
        if code {
            span = span.mono().size(15.0).color(look.tertiary).bg(look.fill, 2.0);
        }
        self.spans.push(span);
    }

    /// Takes what belongs into the line. Anything else ends it.
    fn take(&mut self, look: &Look, event: &Event) -> bool {
        match event {
            Event::Text(said) => self.put(look, said, false),
            Event::Code(said) => self.put(look, said, true),
            Event::SoftBreak | Event::HardBreak => self.put(look, "\n", false),
            Event::TaskListMarker(done) => self.put(look, if *done { "☑ " } else { "☐ " }, false),
            Event::Start(Tag::Strong) => self.bold += 1,
            Event::End(TagEnd::Strong) => self.bold -= 1,
            Event::Start(Tag::Emphasis) => self.slant += 1,
            Event::End(TagEnd::Emphasis) => self.slant -= 1,
            Event::Start(Tag::Link { dest_url, .. }) => self.link = Some(dest_url.to_string()),
            Event::End(TagEnd::Link) => self.link = None,
            Event::Start(Tag::Image { .. } | Tag::Strikethrough) | Event::End(TagEnd::Image | TagEnd::Strikethrough) => {}
            _ => return false,
        }
        true
    }

    /// Lays the line down and starts a new one.
    fn lay(&mut self, marks: &Marks, font: TextStyle, color: Color) -> Option<El> {
        let mut line = std::mem::take(self);
        line.spans.extend(marks.on(&line.text));
        (!line.text.trim().is_empty()).then(|| linked(rich(line.text, line.spans).font(font).color(color).w_full().wrap_anywhere(), line.links))
    }
}

/// Everything up to the end of what it stands in.
fn blocks<'a>(look: &'static Look, marks: &Marks, all: &mut dyn Iterator<Item = Event<'a>>) -> Vec<El> {
    let (mut done, mut words) = (Vec::new(), Words::default());
    while let Some(event) = all.next() {
        if words.take(look, &event) {
            continue;
        }
        let font = match &event {
            Event::End(TagEnd::Heading(HeadingLevel::H1 | HeadingLevel::H2)) => look::TITLE_LARGE,
            Event::End(TagEnd::Heading(_)) => look::SHEET,
            _ => look::SAID,
        };
        done.extend(words.lay(marks, font, look.ink));
        match event {
            Event::Start(Tag::CodeBlock(kind)) => done.push(code(look, marks, &kind, all)),
            Event::Start(Tag::List(first)) => done.push(list(look, marks, first, all)),
            Event::Start(Tag::BlockQuote(_)) => {
                let said = col().grow(1.0).shrink().min_w(0.0).gap(10.0).children(blocks(look, marks, all));
                done.push(row().w_full().gap(12.0).child(el().w(3.0).self_stretch().radius(1.5).fill(look.line)).child(said));
            }
            Event::Start(Tag::Table(_)) => done.push(table(look, marks, all)),
            Event::Rule => done.push(el().w_full().h(1.0).my(6.0).fill(look.hairline)),
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::HtmlBlock) => {}
            Event::End(_) => break,
            _ => {}
        }
    }
    done.extend(words.lay(marks, look::SAID, look.ink));
    done
}

fn list<'a>(look: &'static Look, marks: &Marks, first: Option<u64>, all: &mut dyn Iterator<Item = Event<'a>>) -> El {
    let (mut lines, mut number) = (col().w_full().gap(8.0), first);
    while let Some(event) = all.next() {
        match event {
            Event::Start(Tag::Item) => {
                let mark = number.map_or("•".to_string(), |number| format!("{number}."));
                let said = col().grow(1.0).shrink().min_w(0.0).gap(8.0).children(blocks(look, marks, all));
                lines = lines.child(row().w_full().child(text(mark).font(look::SAID).color(look.ink).w(24.0)).child(said));
                number = number.map(|number| number + 1);
            }
            Event::End(_) => break,
            _ => {}
        }
    }
    lines
}

fn code<'a>(look: &'static Look, marks: &Marks, kind: &CodeBlockKind, all: &mut dyn Iterator<Item = Event<'a>>) -> El {
    let name = match kind {
        CodeBlockKind::Fenced(name) => name.split([' ', ',', '{']).next().unwrap_or_default().to_string(),
        CodeBlockKind::Indented => String::new(),
    };
    let mut code = String::new();
    while let Some(Event::Text(said)) = all.next() {
        code.push_str(&said);
    }
    boxed(look, &name, code.trim_end(), marks)
}

/// Code, or what a program said, in a box that scrolls sideways.
pub fn boxed(look: &'static Look, name: &str, code: &str, marks: &Marks) -> El {
    let copied = code.to_string();
    let copy = el()
        .role("button")
        .label("Copy")
        .size(44.0, 40.0)
        .center()
        .radius(12.0)
        .ink(look.ink, 40.0)
        .child(icon(&icons::COPY, 18.0).color(look.soft))
        .on_press(move |_: &mut State, tx: &mut Tx| tx.copy(copied.clone()));
    let head = row().w_full().h(40.0).pl(14.0).center_y().child(text(name).font(look::LABEL).color(look.soft).grow(1.0)).child(copy);
    let said = rich(code, marks.on(code)).font(CODE).color(look.ink).nowrap().px(14.0).pb(14.0);
    col().w_full().radius(12.0).fill(look.fill).child(head).child(sideways(said))
}

/// Rows and columns.
fn table<'a>(look: &'static Look, marks: &Marks, all: &mut dyn Iterator<Item = Event<'a>>) -> El {
    let mut lines: Vec<Vec<Words>> = Vec::new();
    while let Some(event) = all.next() {
        match event {
            Event::Start(Tag::TableHead | Tag::TableRow) => lines.push(Vec::new()),
            Event::Start(Tag::TableCell) => {
                if let Some(line) = lines.last_mut() {
                    line.push(Words::default());
                }
            }
            Event::End(TagEnd::Table) => break,
            event => {
                if let Some(cell) = lines.last_mut().and_then(|line| line.last_mut()) {
                    cell.take(look, &event);
                }
            }
        }
    }
    let columns = lines.iter().map(Vec::len).max().unwrap_or(0);
    let widest = |i: usize| lines.iter().filter_map(|line| line.get(i)).map(|cell| measure(&cell.text, &[], look::BODY, None).0).fold(32.0, f32::max);
    let wide: Vec<f32> = (0..columns).map(|i| widest(i).min(220.0).ceil() + 26.0).collect();
    let mut grid = col();
    for (n, line) in lines.into_iter().enumerate() {
        if n > 0 {
            grid = grid.child(el().w_full().h(1.0).fill(look.hairline));
        }
        let font = if n == 0 { look::TITLE_SMALL } else { look::BODY };
        let cells: Vec<El> = line.into_iter().zip(&wide).map(|(mut cell, wide)| {
            cell.spans.extend(marks.on(&cell.text));
            rich(cell.text, cell.spans).font(font).color(look.ink).w(*wide).px(12.0).py(9.0).wrap_anywhere()
        }).collect();
        grid = grid.child(row().children(cells));
    }
    col().w_full().radius(12.0).border(1.0, look.hairline).child(sideways(grid))
}

/// What is too wide for the page can be pushed aside with the finger.
fn sideways(child: El) -> El {
    el().w_full().scroll_x().child(child)
}
