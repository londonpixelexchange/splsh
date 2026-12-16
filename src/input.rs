//! Picking mouse clicks, keys and the terminal's answers out of what it sends us.

use crate::colour::Rgb;
use regex::bytes::Regex;
use std::sync::LazyLock;

static MOUSE_SGR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u)\x1b\[<(\d+);(\d+);(\d+)([Mm])").unwrap());
static MOUSE_X10: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s-u)\x1b\[M(.)(.)(.)").unwrap());
static PARTIAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s-u)\x1b(\[(<[\d;]*|M.{0,2})?)?$").unwrap());
static OTHER_ESC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u)\x1b\[[\d;?]*[A-Za-z~]").unwrap());

static OSC_BACKGROUND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u)\x1b\]11;rgba?:([0-9a-fA-F]{1,4})/([0-9a-fA-F]{1,4})/([0-9a-fA-F]{1,4})")
        .unwrap()
});
static OSC_ANY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?-u)\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)").unwrap());
static OSC_PARTIAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s-u)\x1b\][^\x07]*$").unwrap());

/// Is the terminal's answer to "what is your background colour?" in buf yet?
pub fn has_background_answer(buf: &[u8]) -> bool {
    OSC_BACKGROUND.is_match(buf)
}

/// The terminal's answers to our questions (OSC sequences) taken out of buf.
/// Returns (the background colour if it is among them, the rest of buf, an
/// unfinished answer to keep for next time).
pub fn osc_replies(buf: &[u8]) -> (Option<Rgb>, Vec<u8>, Vec<u8>) {
    let mut colour = None;
    for caps in OSC_BACKGROUND.captures_iter(buf) {
        let part = |i: usize| {
            let g = std::str::from_utf8(&caps[i]).unwrap();
            let max = 16f64.powi(g.len() as i32) - 1.0;
            (u32::from_str_radix(g, 16).unwrap() as f64 * 255.0 / max + 0.5) as u8
        };
        colour = Some((part(1), part(2), part(3)));
    }
    let buf = OSC_ANY.replace_all(buf, &b""[..]).into_owned();
    let held = OSC_PARTIAL
        .find(&buf)
        .map(|m| m.as_bytes().to_vec())
        .unwrap_or_default();
    if held.len() > 48 {
        // far too long for an answer: not one after all
        return (
            colour,
            OSC_PARTIAL.replace(&buf, &b""[..]).into_owned(),
            Vec::new(),
        );
    }
    let rest = buf[..buf.len() - held.len()].to_vec();
    (colour, rest, held)
}

/// Left-button presses in buf as (column, row), both starting at 1.
/// Returns (clicks, unfinished escape sequence to keep, everything else typed).
pub fn clicks(buf: &[u8]) -> (Vec<(i64, i64)>, Vec<u8>, Vec<u8>) {
    let mut found = Vec::new();
    let left_press = |b: i64| b & 3 == 0 && b & 32 == 0 && b & 64 == 0; // not drag or wheel
    for caps in MOUSE_SGR.captures_iter(buf) {
        let num = |i: usize| {
            std::str::from_utf8(&caps[i])
                .unwrap()
                .parse::<i64>()
                .unwrap_or(-1)
        };
        if &caps[4] == b"M" && num(1) >= 0 && left_press(num(1)) {
            found.push((num(2), num(3)));
        }
    }
    let buf = MOUSE_SGR.replace_all(buf, &b""[..]).into_owned();
    for caps in MOUSE_X10.captures_iter(&buf) {
        let (b, x, y) = (
            caps[1][0] as i64 - 32,
            caps[2][0] as i64 - 32,
            caps[3][0] as i64 - 32,
        );
        if left_press(b) {
            found.push((x, y));
        }
    }
    let buf = MOUSE_X10.replace_all(&buf, &b""[..]).into_owned();
    // a mouse report split across two reads
    let rest = PARTIAL
        .find(&buf)
        .map(|m| m.as_bytes().to_vec())
        .unwrap_or_default();
    let typed = OTHER_ESC
        .replace_all(&buf[..buf.len() - rest.len()], &b""[..])
        .into_owned();
    (found, rest, typed)
}

/// A colour like #202830 or 202830.
pub fn parse_colour(text: &str) -> Result<Rgb, String> {
    let t = text.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    let bad = || format!("--background wants a colour like #202830, not '{text}'");
    if t.len() != 6 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad());
    }
    let p = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).map_err(|_| bad());
    Ok((p(0)?, p(2)?, p(4)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sgr_clicks() {
        let (found, rest, typed) =
            clicks(b"\x1b[<0;20;10Mq\x1b[<0;20;10m\x1b[<32;5;5M\x1b[<64;1;1M\x1b[<2;3;3M");
        assert_eq!(found, vec![(20, 10)]);
        assert!(rest.is_empty());
        assert_eq!(typed, b"q");
    }

    #[test]
    fn x10_clicks() {
        let (found, _, typed) = clicks(&[0x1b, b'[', b'M', 32, 32 + 7, 32 + 3, b'p']);
        assert_eq!(found, vec![(7, 3)]);
        assert_eq!(typed, b"p");
    }

    #[test]
    fn split_reports_wait_for_the_rest() {
        let (found, rest, typed) = clicks(b"r\x1b[<0;20");
        assert!(found.is_empty());
        assert_eq!(rest, b"\x1b[<0;20");
        assert_eq!(typed, b"r");
        let mut joined = rest.clone();
        joined.extend_from_slice(b";10M");
        assert_eq!(clicks(&joined).0, vec![(20, 10)]);
    }

    #[test]
    fn other_escapes_are_ignored() {
        assert_eq!(clicks(b"\x1b[A+\x1b[1;5C").2, b"+");
    }

    #[test]
    fn background_answers() {
        assert_eq!(
            osc_replies(b"\x1b]11;rgb:1e1e/1e1e/2e2e\x1b\\q"),
            (Some((30, 30, 46)), b"q".to_vec(), vec![])
        );
        assert_eq!(
            osc_replies(b"\x1b]11;rgb:00/80/ff\x07p"),
            (Some((0, 128, 255)), b"p".to_vec(), vec![])
        );
        assert_eq!(
            osc_replies(b"ab\x1b]11;rgb:ff"),
            (None, b"ab".to_vec(), b"\x1b]11;rgb:ff".to_vec())
        );
        let (c, rest, held) = osc_replies(b"\x1b]11;rgb:ffff/ffff/ffff\x1b");
        assert_eq!((c, rest.as_slice()), (Some((255, 255, 255)), &b""[..]));
        assert_eq!(held, b"\x1b]11;rgb:ffff/ffff/ffff\x1b");
        let long = [b"\x1b]11;".as_slice(), &[b'x'; 60]].concat();
        assert_eq!(osc_replies(&long), (None, vec![], vec![]));
    }

    #[test]
    fn colours() {
        assert_eq!(parse_colour("#202830"), Ok((0x20, 0x28, 0x30)));
        assert_eq!(parse_colour(" a0B0c0 "), Ok((0xa0, 0xb0, 0xc0)));
        assert!(parse_colour("blue").is_err());
    }
}
