//! Turning the water into terminal updates.

use crate::colour::Cell;
use crate::pond::Pond;
use std::fmt::Write;

#[derive(Default)]
pub struct Renderer {
    no_sync: bool,
    previous: Vec<usize>,
    current: Vec<usize>,
    output: String,
    status: String,
    flat: bool,
    clear: bool,
}

impl Renderer {
    pub fn new(no_sync: bool) -> Self {
        Self {
            no_sync,
            ..Self::default()
        }
    }

    pub fn resize(&mut self) {
        self.invalidate();
        self.clear = true;
    }

    /// Lighting or colour changes can change the display even at rest.
    pub fn invalidate(&mut self) {
        self.previous.clear();
    }

    pub fn render(
        &mut self,
        pond: &Pond,
        cells: &[Cell],
        status: Option<&str>,
        cols: usize,
        half: bool,
        cw: usize,
    ) -> &str {
        let out = &mut self.output;
        out.clear();
        if !self.no_sync {
            out.push_str("\x1b[?2026h");
        }
        let prefix = out.len();
        if self.clear {
            out.push_str("\x1b[2J");
            self.clear = false;
        }
        let first = self.previous.is_empty();
        let stride = pond.w * if half { 2 } else { 1 };
        if first || !self.flat || !pond.settled() {
            pond.levels(&mut self.current);
            for (line, row) in self.current.chunks(stride).enumerate() {
                let offset = line * stride;
                let old = if first {
                    &[][..]
                } else {
                    &self.previous[offset..offset + row.len()]
                };
                if old != row {
                    ansi_row(out, line, row, old, cells, pond.w, cw);
                }
            }
            std::mem::swap(&mut self.current, &mut self.previous);
            self.flat = pond.settled();
        }
        if let Some(text) = status
            && (first || self.status != text)
        {
            self.status.clear();
            self.status.push_str(text);
            write!(
                out,
                "\x1b[{};1H\x1b[0m\x1b[2m",
                pond.h.div_ceil(if half { 2 } else { 1 }) + 1
            )
            .unwrap();
            out.extend(text.chars().take(cols));
            out.push_str("\x1b[0m\x1b[K");
        }
        if out.len() == prefix {
            out.clear();
        } else if !self.no_sync {
            out.push_str("\x1b[?2026l");
        }
        out
    }
}

fn ansi_row(
    out: &mut String,
    line: usize,
    row: &[usize],
    old: &[usize],
    cells: &[Cell],
    width: usize,
    cw: usize,
) {
    let (top, bottom) = row.split_at(width);
    let half = !bottom.is_empty();
    let draw = |out: &mut String, start: usize, end: usize| {
        write!(out, "\x1b[{};{}H", line + 1, start * cw + 1).unwrap();
        if half {
            let (mut fg, mut bg) = (usize::MAX, usize::MAX);
            for (&t, &b) in top[start..end].iter().zip(&bottom[start..end]) {
                if t == b {
                    if bg != b {
                        out.push_str(&cells[b].bg);
                        bg = b;
                    }
                    out.push(' ');
                    continue;
                }
                // Invert the block when that saves a colour change.
                let flip = b == fg || t == bg;
                let (front, back) = if flip { (b, t) } else { (t, b) };
                if back != bg && front != fg {
                    // Both codes are SGR. Join their parameters under one CSI.
                    let background = &cells[back].bg;
                    out.push_str(&background[..background.len() - 1]);
                    out.push(';');
                    out.push_str(&cells[front].fg[2..]);
                } else if back != bg {
                    out.push_str(&cells[back].bg);
                } else if front != fg {
                    out.push_str(&cells[front].fg);
                }
                fg = front;
                bg = back;
                out.push(if flip { '▄' } else { '▀' });
            }
        } else {
            let mut last = None;
            for &i in &top[start..end] {
                let code = cells[i].bg.as_str();
                if last != Some(code) {
                    out.push_str(code);
                    last = Some(code);
                }
                out.push_str(&cells[i].text);
            }
        }
        out.push_str("\x1b[0m");
    };
    if old.is_empty() {
        draw(out, 0, width);
        return;
    }
    let same = |x: usize| old[x] == top[x] && (!half || old[width + x] == bottom[x]);
    let before = out.len();
    let mut x = 0;
    let mut runs = 0;
    while x < width {
        if same(x) {
            x += 1;
            continue;
        }
        let start = x;
        x += 1;
        while x < width && !same(x) {
            x += 1;
        }
        draw(out, start, x);
        runs += 1;
    }
    // Compare actual encoded sizes only for fragmented rows. Selecting the
    // cheaper form per row also bounds the total by a complete redraw.
    if runs > 1 {
        let split = out.len();
        draw(out, 0, width);
        if out.len() - split < split - before {
            out.replace_range(before..split, "");
        } else {
            out.truncate(split);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour::{Mode, build_cells};
    use crate::pond::Edges;

    #[test]
    fn idle_frames_only_redraw_status_when_it_changes() {
        let p = Pond::new(10, 4, 0.98, Edges::Reflect);
        let cells = build_cells(Mode::TrueColour, 1, 0, 0., 100, (0, 0, 0), 2);
        let mut r = Renderer::default();
        let first = r.render(&p, &cells, Some("hint"), 10, true, 1).to_owned();
        assert!(first.contains("hint"));
        assert_eq!(r.render(&p, &cells, Some("hint"), 10, true, 1), "");
        assert_eq!(
            r.render(&p, &cells, Some(""), 10, true, 1),
            "\x1b[?2026h\x1b[3;1H\x1b[0m\x1b[2m\x1b[0m\x1b[K\x1b[?2026l"
        );
        r.invalidate();
        assert_eq!(r.render(&p, &cells, Some("hint"), 10, true, 1), first);
    }

    #[test]
    fn unsynchronised_frames_keep_the_same_payload() {
        let p = Pond::new(10, 4, 0.98, Edges::Reflect);
        let cells = build_cells(Mode::TrueColour, 1, 0, 0., 100, (0, 0, 0), 2);
        let mut sync = Renderer::new(false);
        let mut plain = Renderer::new(true);
        let body = plain.render(&p, &cells, None, 10, true, 1);
        assert!(!body.contains("?2026"));
        assert_eq!(
            sync.render(&p, &cells, None, 10, true, 1),
            format!("\x1b[?2026h{body}\x1b[?2026l")
        );
        assert!(plain.render(&p, &cells, None, 10, true, 1).is_empty());
    }

    #[test]
    fn reversed_halves_reuse_both_colours() {
        for mode in [Mode::TrueColour, Mode::C256] {
            let cells = build_cells(mode, 1, 0, 0., 100, (0, 0, 0), 1);
            let mut out = String::new();
            ansi_row(&mut out, 0, &[0, 160, 160, 0], &[], &cells, 2, 1);
            let bg = cells[160].bg.strip_suffix('m').unwrap();
            let fg = cells[0].fg.strip_prefix("\x1b[").unwrap();
            assert_eq!(out, format!("\x1b[1;1H{bg};{fg}▀▄\x1b[0m"));
        }
    }

    #[test]
    fn separated_runs_and_cheaper_full_rows() {
        let cells = build_cells(Mode::Ascii, 1, 0, 0., 100, (0, 0, 0), 1);
        let mut row = [80; 80];
        row[1] = 160;
        row[2] = 160;
        row[77] = 160;
        let mut out = String::new();
        ansi_row(&mut out, 0, &row, &[80; 80], &cells, 80, 1);
        assert_eq!(out, "\x1b[1;2H@@\x1b[0m\x1b[1;78H@\x1b[0m");
        for i in (0..80).step_by(2) {
            row[i] = 160;
        }
        out.clear();
        ansi_row(&mut out, 0, &row, &[80; 80], &cells, 80, 1);
        let mut full = String::new();
        ansi_row(&mut full, 0, &row, &[], &cells, 80, 1);
        assert_eq!(out, full);
    }

    #[test]
    fn partial_rows_use_terminal_coordinates() {
        for (half, cw, mode) in [
            (true, 1, Mode::TrueColour),
            (false, 2, Mode::Ascii),
            (false, 1, Mode::C256),
        ] {
            let mut p = Pond::new(10, 4, 0.98, Edges::Reflect);
            let cells = build_cells(mode, cw, 0, 0., 100, (0, 0, 0), 2);
            let mut r = Renderer::default();
            r.render(&p, &cells, None, 10 * cw, half, cw);
            p.drop(3, 3, 1.0);
            let frame = r.render(&p, &cells, None, 10 * cw, half, cw);
            assert!(frame.contains(&format!(
                "\x1b[{};{}H",
                if half { 2 } else { 4 },
                3 * cw + 1
            )));
            assert_eq!(frame.matches('H').count(), 1);
            if half {
                assert!(frame.contains('▀'));
            }
            assert!(r.render(&p, &cells, None, 10 * cw, half, cw).is_empty());
        }
    }
}
