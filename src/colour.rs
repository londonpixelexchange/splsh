//! Palettes and the colour table: what to print for each height of water.

pub type Rgb = (u8, u8, u8);

pub const ESC: &str = "\x1b";
pub const RAMP: &[u8] = b" .:-=+*#%@";
/// Colour table steps across heights -20..20.
pub const LEVELS: usize = 161;
/// Where each palette's six colours sit.
pub const HEIGHTS: [f64; 6] = [-20.0, -8.0, 0.0, 8.0, 14.0, 20.0];
/// Steps from no vignette (0) to all background (FADES - 1).
pub const FADES: usize = 65;

/// Trough ... still water ... crest.
pub const PALETTES: [(&str, [Rgb; 6]); 6] = [
    (
        "ocean",
        [
            (3, 12, 38),
            (8, 40, 100),
            (16, 78, 160),
            (60, 150, 220),
            (140, 210, 245),
            (235, 250, 255),
        ],
    ),
    (
        "lagoon",
        [
            (2, 20, 24),
            (5, 60, 70),
            (10, 110, 120),
            (60, 180, 170),
            (150, 230, 210),
            (240, 255, 250),
        ],
    ),
    (
        "ink",
        [
            (5, 5, 8),
            (25, 25, 32),
            (50, 52, 60),
            (110, 112, 120),
            (190, 192, 200),
            (250, 250, 252),
        ],
    ),
    (
        "lava",
        [
            (20, 0, 0),
            (90, 10, 0),
            (160, 40, 0),
            (230, 110, 10),
            (255, 190, 60),
            (255, 250, 210),
        ],
    ),
    (
        "dusk",
        [
            (15, 5, 30),
            (50, 20, 80),
            (100, 40, 120),
            (190, 80, 140),
            (250, 160, 150),
            (255, 235, 210),
        ],
    ),
    (
        "moss",
        [
            (5, 15, 5),
            (20, 50, 20),
            (40, 90, 40),
            (100, 150, 60),
            (180, 210, 120),
            (245, 250, 220),
        ],
    ),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    TrueColour,
    C256,
    Ascii,
}

/// One entry of the colour table.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// Escape code that sets this colour as the background.
    pub bg: String,
    /// What to print for a whole cell.
    pub text: String,
    /// Escape code that sets this colour as the foreground.
    pub fg: String,
}

fn rgb_to_hsv(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    // as Python's colorsys
    let maxc = r.max(g).max(b);
    let minc = r.min(g).min(b);
    let v = maxc;
    if minc == maxc {
        return (0.0, 0.0, v);
    }
    let rangec = maxc - minc;
    let s = rangec / maxc;
    let rc = (maxc - r) / rangec;
    let gc = (maxc - g) / rangec;
    let bc = (maxc - b) / rangec;
    let h = if r == maxc {
        bc - gc
    } else if g == maxc {
        2.0 + rc - bc
    } else {
        4.0 + gc - rc
    };
    ((h / 6.0).rem_euclid(1.0), s, v)
}

fn hsv_to_rgb(h: f64, s: f64, v: f64) -> (f64, f64, f64) {
    // as Python's colorsys
    if s == 0.0 {
        return (v, v, v);
    }
    let i = (h * 6.0) as i64;
    let f = h * 6.0 - i as f64;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

/// The same colour turned round the colour wheel.
pub fn turn(rgb: Rgb, degrees: f64) -> Rgb {
    if degrees == 0.0 {
        return rgb;
    }
    let (h, s, v) = rgb_to_hsv(
        rgb.0 as f64 / 255.0,
        rgb.1 as f64 / 255.0,
        rgb.2 as f64 / 255.0,
    );
    let (r, g, b) = hsv_to_rgb((h + degrees / 360.0).rem_euclid(1.0), s, v);
    let c = |x: f64| (x * 255.0 + 0.5) as i64 as u8;
    (c(r), c(g), c(b))
}

fn colour_at(stops: &[(f64, Rgb)], v: f64) -> Rgb {
    let v = v.clamp(-20.0, 20.0);
    for pair in stops.windows(2) {
        let ((v0, c0), (v1, c1)) = (pair[0], pair[1]);
        if v <= v1 {
            let f = (v - v0) / (v1 - v0);
            let mix = |a: u8, b: u8| (a as f64 + f * (b as f64 - a as f64)) as i64 as u8;
            return (mix(c0.0, c1.0), mix(c0.1, c1.1), mix(c0.2, c1.2));
        }
    }
    stops[stops.len() - 1].1
}

/// Nearest colour in xterm's 256-colour cube.
pub fn cube(c: Rgb) -> u32 {
    let q = |x: u8| (x as f64 * 5.0 / 255.0 + 0.5) as u32;
    16 + 36 * q(c.0) + 6 * q(c.1) + q(c.2)
}

pub fn palette_index(name: &str) -> usize {
    PALETTES
        .iter()
        .position(|(n, _)| *n == name)
        .expect("known palette")
}

/// What to print for each height step. With fades, the table repeats fades
/// times, each time faded further towards background: entry fade * LEVELS + step.
pub fn build_cells(
    mode: Mode,
    width: usize,
    palette: usize,
    hue: f64,
    bright: i64,
    background: Rgb,
    fades: usize,
) -> Vec<Cell> {
    let scale = bright as f64 / 100.0;
    let stops: Vec<(f64, Rgb)> = HEIGHTS
        .iter()
        .zip(PALETTES[palette].1.iter())
        .map(|(&h, &c)| {
            let t = turn(c, hue);
            let s = |x: u8| ((x as f64 * scale + 0.5) as i64).min(255) as u8;
            (h, (s(t.0), s(t.1), s(t.2)))
        })
        .collect();
    let mut cells = Vec::with_capacity(fades * LEVELS);
    for f in 0..fades {
        let k = if fades > 1 {
            f as f64 / (fades - 1) as f64
        } else {
            0.0
        };
        for i in 0..LEVELS {
            let v = -20.0 + 40.0 * i as f64 / (LEVELS - 1) as f64;
            let mut c = colour_at(&stops, v);
            if k != 0.0 {
                let mix = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * k + 0.5) as i64 as u8;
                c = (
                    mix(c.0, background.0),
                    mix(c.1, background.1),
                    mix(c.2, background.2),
                );
            }
            cells.push(match mode {
                Mode::TrueColour => Cell {
                    bg: format!("{ESC}[48;2;{};{};{}m", c.0, c.1, c.2),
                    text: " ".repeat(width),
                    fg: format!("{ESC}[38;2;{};{};{}m", c.0, c.1, c.2),
                },
                Mode::C256 => Cell {
                    bg: format!("{ESC}[48;5;{}m", cube(c)),
                    text: " ".repeat(width),
                    fg: format!("{ESC}[38;5;{}m", cube(c)),
                },
                Mode::Ascii => {
                    // no colours to fade, so fade the characters towards a blank
                    let base = (((v + 20.0) * 10.0 / 41.0) as i64).min(9) as f64;
                    let ch = RAMP[(base * (1.0 - k) + 0.5) as usize] as char;
                    Cell {
                        bg: String::new(),
                        text: ch.to_string().repeat(width),
                        fg: String::new(),
                    }
                }
            });
        }
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_round_the_wheel() {
        assert_eq!(turn((16, 78, 160), 0.0), (16, 78, 160));
        // a full turn comes back (to within rounding)
        let c = turn((16, 78, 160), 360.0);
        assert!(
            (c.0 as i32 - 16).abs() <= 1
                && (c.1 as i32 - 78).abs() <= 1
                && (c.2 as i32 - 160).abs() <= 1
        );
    }

    #[test]
    fn cube_corners() {
        assert_eq!(cube((0, 0, 0)), 16);
        assert_eq!(cube((255, 255, 255)), 231);
    }

    #[test]
    fn table_sizes() {
        assert_eq!(
            build_cells(Mode::TrueColour, 1, 0, 0.0, 100, (0, 0, 0), FADES).len(),
            FADES * LEVELS
        );
        let ascii = build_cells(Mode::Ascii, 2, 0, 0.0, 100, (0, 0, 0), FADES);
        assert_eq!(ascii[FADES * LEVELS - 1].text, "  "); // fully faded is blank
    }
}
