use crate::{Font, Point, Rect, Size};
use std::{ops::Range, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;

/// Single-line font geometry in logical pixels, with UTF-8 byte offsets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextMetrics {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    pub carets: Vec<(usize, f32)>,
}
pub trait TextSystem {
    fn measure(&self, text: &str, font: &Font) -> TextMetrics;
}
/// Deterministic geometry for headless tests. Native and remote hosts install their own.
#[derive(Default)]
pub struct TestFonts;
impl TextSystem for TestFonts {
    fn measure(&self, text: &str, font: &Font) -> TextMetrics {
        let mut x = 0.;
        let mut carets = vec![(0, 0.)];
        for (i, c) in text.grapheme_indices(true) {
            x += font.size * if c.is_ascii() { 0.6 } else { 1. };
            carets.push((i + c.len(), x));
        }
        TextMetrics {
            width: x,
            ascent: font.size * 0.8,
            descent: font.size * 0.2,
            carets,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TextLine {
    pub range: Range<usize>,
    pub text: Arc<str>,
    pub metrics: TextMetrics,
    pub baseline: f32,
    pub top: f32,
    pub height: f32,
}
impl TextLine {
    pub fn x(&self, offset: usize) -> f32 {
        let i = offset.clamp(self.range.start, self.range.end) - self.range.start;
        self.metrics
            .carets
            .iter()
            .min_by_key(|(j, _)| j.abs_diff(i))
            .map_or(0., |p| p.1)
    }
    pub fn hit(&self, x: f32) -> usize {
        self.range.start
            + self
                .metrics
                .carets
                .iter()
                .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))
                .map_or(0, |p| p.0)
    }
}
#[derive(Debug, Clone, Default)]
pub struct TextLayout {
    pub size: Size,
    pub lines: Vec<TextLine>,
}
impl TextLayout {
    pub fn new(system: &dyn TextSystem, text: &str, font: &Font, wrap: f32) -> Self {
        let mut layout = Self::default();
        let mut start = 0;
        for raw in text.split('\n') {
            let para = raw.strip_suffix('\r').unwrap_or(raw);
            let metrics = system.measure(para, font);
            if metrics.width <= wrap || para.is_empty() || !wrap.is_finite() {
                layout.push(start, para, metrics, font);
            } else {
                let breaks: Vec<_> = unicode_linebreak::linebreaks(para)
                    .map(|(i, _)| i)
                    .collect();
                let mut positions = metrics.carets;
                positions.sort_by_key(|a| a.0);
                let mut base = 0;
                while base < para.len() {
                    let mut width = 0.;
                    let mut last = base;
                    let mut legal = base;
                    let mut prev = positions
                        .get(positions.partition_point(|a| a.0 < base))
                        .map_or(0., |p| p.1);
                    for (i, c) in para[base..].grapheme_indices(true) {
                        let next = base + i + c.len();
                        let pos = positions
                            .get(positions.partition_point(|a| a.0 < next))
                            .map_or(metrics.width, |p| p.1);
                        width += (pos - prev).abs();
                        prev = pos;
                        if width > wrap && last > base {
                            break;
                        }
                        last = next;
                        if breaks.binary_search(&next).is_ok() {
                            legal = last
                        }
                    }
                    let end = if last == para.len() || legal == base {
                        last
                    } else {
                        legal
                    };
                    let line = &para[base..end];
                    layout.push(start + base, line, system.measure(line, font), font);
                    base = end;
                }
            }
            start += raw.len() + 1;
        }
        layout
    }
    fn push(&mut self, start: usize, text: &str, metrics: TextMetrics, font: &Font) {
        let top = self.size.height;
        let height = (metrics.ascent + metrics.descent).max(font.size * 1.2);
        let baseline = top + (height + metrics.ascent - metrics.descent) / 2.;
        self.size.width = self.size.width.max(metrics.width);
        self.size.height += height;
        self.lines.push(TextLine {
            range: start..start + text.len(),
            text: text.into(),
            metrics,
            top,
            height,
            baseline,
        });
    }
    pub fn hit(&self, p: Point) -> usize {
        self.lines
            .iter()
            .find(|l| p.y < l.top + l.height)
            .or_else(|| self.lines.last())
            .map_or(0, |l| l.hit(p.x))
    }
    pub fn line_at(&self, offset: usize) -> Option<&TextLine> {
        self.lines.iter().rev().find(|l| l.range.start <= offset)
    }
    pub fn caret(&self, offset: usize) -> Rect {
        self.line_at(offset).map_or(Rect::default(), |l| {
            Rect::new(l.x(offset), l.top, 1., l.height)
        })
    }
    pub fn selection(&self, range: Range<usize>) -> impl Iterator<Item = Rect> + '_ {
        self.lines.iter().filter_map(move |l| {
            let a = range.start.max(l.range.start);
            let b = range.end.min(l.range.end);
            if b <= a {
                return None;
            }
            let (x, y) = (l.x(a), l.x(b));
            Some(Rect::new(x.min(y), l.top, (y - x).abs(), l.height))
        })
    }
}

#[cfg(any(
    feature = "remote-web",
    all(feature = "native", any(target_os = "linux", target_os = "android"))
))]
mod portable;
#[cfg(any(
    feature = "remote-web",
    all(feature = "native", any(target_os = "linux", target_os = "android"))
))]
pub use portable::PortableFonts;
