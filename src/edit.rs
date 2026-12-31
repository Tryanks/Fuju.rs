//! Text editing works in UTF-8 offsets. Preedit is never committed to the model.
use crate::*;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
#[derive(Clone, Default)]
struct Snapshot {
    text: String,
    anchor: usize,
    cursor: usize,
}

#[derive(Default)]
pub struct Editor {
    current: Snapshot,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    pub multiline: bool,
    pub(crate) composition: Option<(String, usize)>,
    pub(crate) offset: Point,
}

#[derive(Copy, Clone)]
pub(crate) enum Transfer {
    Copy,
    Cut,
}
fn floor(text: &str, n: usize) -> usize {
    text.floor_char_boundary(n.min(text.len()))
}
impl Editor {
    pub fn new(text: String) -> Self {
        Self {
            current: Snapshot {
                text,
                ..Default::default()
            },
            ..Default::default()
        }
    }
    pub fn text(&self) -> &str {
        &self.current.text
    }
    pub fn cursor(&self) -> usize {
        self.current.cursor
    }
    pub fn selection(&self) -> Range<usize> {
        let a = self.current.anchor;
        let b = self.cursor();
        a.min(b)..a.max(b)
    }
    pub fn select(&mut self, anchor: usize, cursor: usize) {
        self.current.anchor = floor(self.text(), anchor);
        self.current.cursor = floor(self.text(), cursor);
    }
    pub fn sync(&mut self, text: &str) {
        if self.text() == text {
            return;
        }
        self.current.text = text.to_owned();
        self.select(self.current.anchor, self.cursor());
        self.composition = None;
        self.undo.clear();
        self.redo.clear();
    }
    fn before_edit(&mut self) {
        if self.undo.len() >= 100 {
            self.undo.remove(0);
        }
        self.undo.push(self.current.clone());
        self.redo.clear();
        self.composition = None;
    }
    pub fn replace(&mut self, s: &str) {
        self.before_edit();
        let range = self.selection();
        let p = range.start + s.len();
        self.current.text.replace_range(range, s);
        self.select(p, p);
    }
    pub fn undo(&mut self) {
        if let Some(v) = self.undo.pop() {
            self.composition = None;
            self.redo.push(std::mem::replace(&mut self.current, v));
        }
    }
    pub fn redo(&mut self) {
        if let Some(v) = self.redo.pop() {
            self.composition = None;
            self.undo.push(std::mem::replace(&mut self.current, v));
        }
    }
    pub fn selected(&self) -> &str {
        &self.text()[self.selection()]
    }
    pub fn presented(&self) -> std::borrow::Cow<'_, str> {
        let Some((s, _)) = &self.composition else {
            return self.text().into();
        };
        let mut v = self.text().to_owned();
        v.replace_range(self.selection(), s);
        v.into()
    }
    pub fn presented_caret(&self) -> usize {
        self.composition
            .as_ref()
            .map_or(self.cursor(), |(_, n)| self.selection().start + n)
    }
    fn adjacent(&self, left: bool, word: bool) -> usize {
        let (p, s) = (self.cursor(), self.text());
        if word {
            if left {
                s[..p]
                    .unicode_word_indices()
                    .next_back()
                    .map_or(0, |(i, _)| i)
            } else {
                s[p..]
                    .unicode_word_indices()
                    .next()
                    .map_or(s.len(), |(i, w)| p + i + w.len())
            }
        } else if left {
            s[..p]
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i)
        } else {
            s[p..].graphemes(true).next().map_or(p, |g| p + g.len())
        }
    }
    fn go(&mut self, p: usize, extend: bool) {
        self.select(if extend { self.current.anchor } else { p }, p)
    }
    pub(crate) fn reveal(&mut self, layout: &TextLayout, area: Size) {
        let caret = layout.caret(self.presented_caret());
        self.offset.x = self
            .offset
            .x
            .max(caret.right() - area.width)
            .min(caret.x)
            .max(0.);
        self.offset.y = self
            .offset
            .y
            .max(caret.bottom() - area.height)
            .min(caret.y)
            .max(0.);
    }
    /// Input consumed by the editor never bubbles as an application shortcut.
    pub fn handle(
        &mut self,
        event: &Event,
        layout: &TextLayout,
        clipboard: &mut Option<String>,
    ) -> bool {
        let mut transfer = None;
        let handled = self.handle_deferred(event, layout, &mut transfer);
        if let Some(op) = transfer {
            *clipboard = Some(self.selected().to_owned());
            if matches!(op, Transfer::Cut) {
                self.replace("");
            }
        }
        handled
    }
    // A host may need to leave the editor borrow to write to the system
    // clipboard. The caller owns the deletion once the write succeeds.
    pub(crate) fn handle_deferred(
        &mut self,
        event: &Event,
        layout: &TextLayout,
        transfer: &mut Option<Transfer>,
    ) -> bool {
        match event {
            Event::Preedit { text, selection } => {
                let pos = selection
                    .as_ref()
                    .map_or(text.len(), |s| floor(text, s.end));
                self.composition = (!text.is_empty()).then(|| (text.clone(), pos))
            }
            Event::Focus(false) => {
                self.composition = None;
                return false;
            }
            Event::Text(s) | Event::Paste(s) => {
                if self.multiline {
                    self.replace(&s.replace("\r\n", "\n").replace('\r', "\n"))
                } else {
                    self.replace(&s.replace(['\n', '\r'], ""))
                }
            }
            Event::Cut | Event::Copy => {
                if self.selection().is_empty() {
                    return false;
                }
                *transfer = Some(if matches!(event, Event::Cut) {
                    Transfer::Cut
                } else {
                    Transfer::Copy
                });
            }
            Event::PointerDown {
                position,
                button: Button::Primary,
                modifiers,
            } => {
                self.composition = None;
                self.go(layout.hit(*position + self.offset), modifiers.shift)
            }
            Event::PointerMove(p) => self.go(layout.hit(*p + self.offset), true),
            Event::Key {
                key,
                down: true,
                modifiers: m,
                ..
            } => {
                if self.composition.is_some() {
                    if key == "Escape" {
                        self.composition = None
                    }
                    return true;
                }
                let primary = m.ctrl || m.meta;
                let word = m.alt || m.ctrl;
                let selection = self.selection();
                match key.as_str() {
                    "a" | "A" if primary => self.select(0, self.text().len()),
                    "c" | "C" if primary => {
                        return self.handle_deferred(&Event::Copy, layout, transfer);
                    }
                    "x" | "X" if primary => {
                        return self.handle_deferred(&Event::Cut, layout, transfer);
                    }
                    "z" | "Z" if primary => {
                        if m.shift {
                            self.redo()
                        } else {
                            self.undo()
                        }
                    }
                    "y" | "Y" if primary => self.redo(),
                    "Backspace" | "Delete" => {
                        if selection.is_empty() {
                            let p = self.adjacent(key == "Backspace", word);
                            self.go(p, true)
                        }
                        if !self.selection().is_empty() {
                            self.replace("")
                        }
                    }
                    "Enter" if self.multiline && !primary => self.replace("\n"),
                    "ArrowLeft" | "ArrowRight" | "Home" | "End" => {
                        let left = key == "ArrowLeft" || key == "Home";
                        let p = if key == "Home" || key == "End" || m.meta {
                            let line = layout.line_at(self.cursor());
                            if left {
                                line.map_or(0, |l| l.range.start)
                            } else {
                                line.map_or(self.text().len(), |l| l.range.end)
                            }
                        } else if !m.shift && !selection.is_empty() {
                            if left { selection.start } else { selection.end }
                        } else {
                            self.adjacent(left, word)
                        };
                        self.go(p, m.shift)
                    }
                    "ArrowUp" | "ArrowDown" if self.multiline => {
                        let c = layout.caret(self.cursor());
                        self.go(
                            layout.hit(Point::new(
                                c.x,
                                c.y + if key == "ArrowUp" { -1. } else { c.height + 1. },
                            )),
                            m.shift,
                        )
                    }
                    _ => return false,
                }
            }
            _ => return false,
        }
        true
    }
}
