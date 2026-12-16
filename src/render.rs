//! Turning the water into one frame of text for the terminal.

use crate::colour::{Cell, ESC};

pub const HALF: &str = "\u{2580}"; // upper half block

/// The whole frame as one string; a colour code is only sent when it changes.
/// With half, each character holds two cells, one above the other: the upper
/// half block's foreground is the top cell and its background the bottom one.
/// With no status line the water fills the last row too.
pub fn render(
    mut rows: Vec<Vec<usize>>,
    cells: &[Cell],
    status: Option<&str>,
    cols: usize,
    half: bool,
) -> String {
    let mut out = String::with_capacity(64 * 1024);
    out.push_str(ESC);
    out.push_str("[H");
    let lines = if half {
        if rows.len() % 2 == 1 {
            let last = rows[rows.len() - 1].clone();
            rows.push(last);
        }
        rows.len() / 2
    } else {
        rows.len()
    };
    for line in 0..lines {
        if half {
            let (top, bottom) = (&rows[2 * line], &rows[2 * line + 1]);
            let (mut fg, mut bg) = (usize::MAX, usize::MAX);
            for (&t, &b) in top.iter().zip(bottom) {
                if b != bg {
                    out.push_str(&cells[b].bg);
                    bg = b;
                }
                if t == b {
                    out.push(' ');
                } else {
                    if t != fg {
                        out.push_str(&cells[t].fg);
                        fg = t;
                    }
                    out.push_str(HALF);
                }
            }
        } else {
            let mut last: Option<&str> = None;
            for &i in &rows[line] {
                let code = cells[i].bg.as_str();
                if last != Some(code) {
                    out.push_str(code);
                    last = Some(code);
                }
                out.push_str(&cells[i].text);
            }
        }
        out.push_str(ESC);
        out.push_str("[0m");
        // a newline after the very last row would scroll the screen
        if status.is_some() || line + 1 < lines {
            out.push_str("\r\n");
        }
    }
    if let Some(status) = status {
        let shown: String = status.chars().take(cols).collect();
        out.push_str(&format!("{ESC}[0m{ESC}[2m{shown}{ESC}[0m{ESC}[K"));
    }
    out
}
