//! Finding things again by some words.

use std::cmp::Reverse;
use std::sync::Arc;

use rune::Span;

use crate::record::{Piece, Project, Record};

/// Some words that all have to be there, in any order.
pub struct Words(Vec<String>);

impl Words {
    pub fn new(words: &str) -> Self {
        Self(words.to_lowercase().split_whitespace().map(String::from).collect())
    }

    pub fn none(&self) -> bool {
        self.0.is_empty()
    }

    fn within(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        self.0.iter().all(|word| text.contains(word))
    }

    /// No words at all.
    pub const NONE: Self = Self(Vec::new());

    /// Whether a project has the words.
    pub fn name(&self, project: &Project) -> bool {
        self.within(&project.name) || self.within(&project.about)
    }

    /// Whether a piece of work has the words, and what else has them unless its own name does.
    pub fn found(&self, piece: &Piece) -> Option<Option<String>> {
        if self.within(&piece.name) {
            return Some(None);
        }
        if let Some(step) = piece.steps.iter().find(|step| self.within(&step.title)) {
            return Some(Some(step.title.to_string()));
        }
        if let Some(project) = piece.project.as_ref().filter(|project| self.within(&format!("{} {}", piece.name, project.name))) {
            return Some(Some(project.name.to_string()));
        }
        let step = piece.steps.iter().find(|step| self.within(&step.summary))?;
        Some(Some(self.around(&step.summary)))
    }

    /// The part of a longer text in which the first of the words stands.
    fn around(&self, text: &str) -> String {
        let low = text.to_lowercase();
        let at = self.0.iter().filter_map(|word| low.find(word.as_str())).min().unwrap_or(0);
        if low.len() != text.len() || !text.is_char_boundary(at) {
            return text.to_string();
        }
        match text[..at].rmatch_indices(' ').nth(3) {
            Some((from, _)) => format!("…{}", &text[from + 1..]),
            None => text.to_string(),
        }
    }

    /// Where the words stand in a line, to make them stand out.
    pub fn marked(&self, text: &str) -> Vec<Span> {
        let low = text.to_lowercase();
        if low.len() != text.len() {
            return Vec::new();
        }
        let mut places: Vec<_> = self.0.iter().flat_map(|word| low.match_indices(word.as_str()).map(|(at, found)| (at, at + found.len()))).collect();
        places.retain(|&(from, to)| text.is_char_boundary(from) && text.is_char_boundary(to));
        places.sort_unstable();
        let mut joined: Vec<(usize, usize)> = Vec::new();
        for (from, to) in places {
            match joined.last_mut() {
                Some(last) if from <= last.1 => last.1 = last.1.max(to),
                _ => joined.push((from, to)),
            }
        }
        joined.into_iter().map(|(from, to)| Span::new(from, to).bold()).collect()
    }
}

/// What some words were found in, the newest first.
pub struct Found<'a> {
    pub projects: Vec<&'a Arc<Project>>,
    /// Each with the title of the step it was found by.
    pub pieces: Vec<(&'a Arc<Piece>, Option<String>)>,
}

impl Record {
    pub fn find(&self, words: &Words) -> Found<'_> {
        let projects = self.projects.iter().filter(|project| words.name(project)).collect();
        let mut pieces: Vec<_> = self.pieces.iter().filter_map(|piece| Some((piece, words.found(piece)?))).collect();
        pieces.sort_by_key(|(piece, _)| Reverse(piece.end));
        Found { projects, pieces }
    }
}
