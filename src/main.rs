//! splsh: Surface Physics Lab in your SHell.
//!
//! A ripple tank in the terminal. A left click drops a raindrop where you
//! clicked; the rings spread, run into each other and die away until the
//! water is flat again. Optional rain.

mod benchmark;
mod colour;
mod input;
#[cfg(test)]
mod parity;
mod pond;
mod render;
mod term;

use clap::Parser;
use colour::{FADES, Mode, PALETTES, Rgb, build_cells, palette_index};
use pond::{Edges, Pond};
use std::time::Instant;

const RAINS: [(&str, f64); 5] = [
    ("none", 0.0),
    ("drip", 0.0),
    ("drizzle", 0.6),
    ("steady", 2.0),
    ("storm", 7.0),
]; // drops per second
const VIGNETTE_STOPS: [f64; 25] = [
    0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 3.5,
    4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0,
]; // where ( and ) step to
const HINT: &str = " click the water   + - [ ] ( ) p r e   q quits";

const KEYS: &str = "\
Keys while it runs:
    + / -   turn the colours round the colour wheel (15 degrees a press)
    [ / ]   darker / brighter (10% a press)
    ( / )   less / more vignette
    p       next palette
    r       next kind of rain
    e       next kind of edge
    q       quit (Ctrl-C works too)

Needs a terminal that reports the mouse (xterm, iTerm2, kitty, GNOME
Terminal, Windows Terminal, tmux with \"set -g mouse on\", ...).";

#[derive(Parser)]
#[command(name = "splsh", version, about = "Click the water: a terminal ripple tank.", after_help = KEYS, infer_long_args = true)]
struct Args {
    /// falling rain (default none: clicks only)
    #[arg(long, default_value = "none", value_parser = ["none", "drip", "drizzle", "steady", "storm"])]
    rain: String,
    /// reflect: waves bounce off the edges; absorb: they fade out as if the pond went on; wrap: they come back in on the other side
    #[arg(long, default_value = "reflect", value_parser = ["reflect", "absorb", "wrap"])]
    edges: String,
    #[arg(long, default_value = "ocean", value_parser = ["ocean", "lagoon", "ink", "lava", "dusk", "moss"])]
    palette: String,
    /// turn the palette this many degrees
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    hue: f64,
    /// percent, 20 to 200
    #[arg(long, default_value_t = 100, allow_negative_numbers = true)]
    brightness: i64,
    /// whole-character cells instead of half blocks
    #[arg(long)]
    full: bool,
    /// with --full: one column per cell
    #[arg(long)]
    mini: bool,
    /// wave steps per 1/30 second, independent of --fps
    #[arg(long, default_value_t = 4, allow_negative_numbers = true)]
    steps: i64,
    /// 256 colours
    #[arg(long = "256")]
    c256: bool,
    /// ASCII
    #[arg(long, visible_alias = "nocolor")]
    nocolour: bool,
    #[arg(long, default_value_t = 30.0, allow_negative_numbers = true)]
    fps: f64,
    /// omit synchronised output markers on terminals where they slow down drawing
    #[arg(long)]
    no_sync: bool,
    /// measure throughput with reproducible drops and print statistics on exit
    #[arg(long)]
    benchmark: bool,
    /// benchmark duration in seconds
    #[arg(long, default_value_t = 30.0, requires = "benchmark")]
    duration: f64,
    #[arg(long, default_value_t = 0.98, allow_negative_numbers = true)]
    damping: f64,
    /// a pool of light up to the left and darker corners (strength 0 to 2, 1 if left out)
    #[arg(long, value_name = "STRENGTH", num_args = 0..=1, default_value_t = 0.0, default_missing_value = "1")]
    pool: f64,
    /// fade the corners towards the terminal's background, 0 to 10, 1 if left out (default: as strong as --pool, otherwise 0)
    #[arg(long, value_name = "AMOUNT", num_args = 0..=1, default_missing_value = "1")]
    vignette: Option<f64>,
    /// the colour the vignette fades to, like #202830 (default: ask the terminal, or black if it does not say)
    #[arg(long, value_name = "COLOUR", value_parser = input::parse_colour)]
    background: Option<Rgb>,
    /// hide the status text at the bottom; the water fills the last row too
    #[arg(long)]
    no_status: bool,
}

/// A small, fast random number generator (xorshift64*), seeded from the clock.
struct Rng(u64);

impl Rng {
    fn new() -> Rng {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        Rng(t ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }
    /// From 0 up to (not including) 1.
    fn random(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.random()
    }
    fn below(&mut self, n: usize) -> i64 {
        ((self.random() * n as f64) as usize).min(n.saturating_sub(1)) as i64
    }
}

/// Write all of bytes to a file descriptor.
fn write_all(fd: libc::c_int, mut bytes: &[u8]) -> bool {
    while !bytes.is_empty() {
        // SAFETY: writes from a valid slice.
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        if n > 0 {
            bytes = &bytes[n as usize..];
        } else if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
        {
            continue;
        } else {
            return false;
        }
    }
    true
}

/// Switches to the alternate screen with the cursor hidden and mouse
/// reports on, and puts everything back when dropped.
struct Screen;

impl Screen {
    fn new() -> Screen {
        // Push the standard arrow on the alternate screen (OSC 22).
        write_all(
            libc::STDOUT_FILENO,
            b"\x1b[?1049h\x1b[?25l\x1b[?1000h\x1b[?1006h\x1b]22;>default\x1b\\\x1b[2J",
        );
        Screen
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        write_all(
            libc::STDOUT_FILENO,
            b"\x1b]22;<\x1b\\\x1b[?1000l\x1b[?1006l\x1b[0m\x1b[?25h\x1b[?1049l",
        );
    }
}

/// A number the way Python's {:g} shows it: 1, 0.5, 2.25.
fn short(v: f64) -> String {
    let s = format!("{:.6}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn main() {
    let a = Args::parse();
    let fail = |msg: &str| -> ! {
        eprintln!("splsh: error: {msg}");
        std::process::exit(2)
    };
    if !(0.0..=2.0).contains(&a.pool) {
        fail("--pool must be from 0 to 2");
    }
    if a.vignette.is_some_and(|v| !(0.0..=10.0).contains(&v)) {
        fail("--vignette must be from 0 to 10");
    }
    if !(a.fps > 0.0 && a.fps.is_finite()) {
        fail("--fps must be more than 0");
    }

    let mode = if a.nocolour {
        Mode::Ascii
    } else if a.c256 {
        Mode::C256
    } else {
        Mode::TrueColour
    };
    if !(a.duration > 0.0 && a.duration.is_finite()) {
        fail("--duration must be positive and finite");
    }
    let half = !(a.full || a.nocolour);
    let cw = if a.mini || half { 1 } else { 2 };
    // Preserve the original mode-dependent behaviour for an explicit --steps 0.
    let steps = (if a.steps != 0 {
        a.steps
    } else if half {
        2
    } else {
        1
    })
    .max(1);
    let radius = if half { 4.5 } else { 2.5 };
    let mut palette = palette_index(&a.palette);
    let mut hue = a.hue.rem_euclid(360.0);
    let mut rain = RAINS.iter().position(|(n, _)| *n == a.rain).unwrap();
    let mut edges = Edges::from_name(&a.edges);
    let mut bright = a.brightness.clamp(20, 200);
    let mut vignette = a.vignette.unwrap_or(a.pool);
    let mut background = a.background.unwrap_or((0, 0, 0));
    let mut cells = build_cells(mode, cw, palette, hue, bright, background, FADES);

    let fd = libc::STDIN_FILENO;
    if !term::is_tty(fd) {
        eprintln!("splsh needs a terminal");
        std::process::exit(1);
    }
    term::catch_signals();
    let _cbreak = match term::Cbreak::new(fd) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("splsh: cannot set up the terminal: {e}");
            std::process::exit(1);
        }
    };
    let screen = Screen::new();

    let mut rng = if a.benchmark { Rng(827) } else { Rng::new() };
    let mut buf: Vec<u8> = Vec::new();
    let ask_background = a.background.is_none() && mode != Mode::Ascii;
    if ask_background {
        write_all(libc::STDOUT_FILENO, b"\x1b]11;?\x1b\\");
    }
    let start = Instant::now();
    while ask_background && !input::has_background_answer(&buf) {
        let left = 0.3 - start.elapsed().as_secs_f64();
        if left <= 0.0 || term::interrupted() {
            break;
        }
        if term::wait_readable(fd, left) {
            match term::read_some(fd) {
                Some(bytes) => buf.extend(bytes),
                None => return,
            }
        }
    }
    let mut stats = benchmark::Stats::new(if a.benchmark {
        (a.fps * a.duration).ceil() as usize
    } else {
        0
    });
    let clock = Instant::now();
    let now = || clock.elapsed().as_secs_f64();
    let tick = 1.0 / a.fps;
    let physics = 1.0 / (30.0 * steps as f64);
    let mut next: f64 = 0.;
    let mut sim: f64 = physics;
    let mut initial_input = !buf.is_empty();
    let mut idle = false;
    let mut sample_at = 0.;
    let (mut note, mut note_until) = (String::new(), 0.0);
    let mut drip_at = 0.0;
    let mut renderer = render::Renderer::new(a.no_sync);
    let mut size = (0, 0);
    let mut pond = Pond::new(1, 1, a.damping, edges);
    let status_rows = if a.no_status { 0 } else { 1 };
    'run: loop {
        let (cols, rows) = term::size();
        if (cols, rows) != size {
            idle = false;
            next = now();
            sim = next + physics;
            renderer.resize();
            size = (cols, rows);
            let h = (rows.saturating_sub(status_rows) * if half { 2 } else { 1 }).max(1);
            pond = Pond::new((cols / cw).max(1), h, a.damping, edges);
            pond.set_pool(a.pool, vignette);
        }
        let t = now();
        if term::interrupted() || (a.benchmark && t >= a.duration) {
            break;
        }
        // Polling once a second also covers terminals which omit SIGWINCH.
        let mut wake = if idle { t + 1.0 } else { next.min(sim) };
        if a.benchmark {
            wake = wake.min(a.duration);
        }
        let readable = term::wait_readable(fd, wake - t);
        if term::resized() {
            continue;
        }
        if idle {
            if !readable {
                continue;
            }
            idle = false;
            next = now();
            sim = next + physics;
        }
        if readable || initial_input {
            initial_input = false;
            if readable {
                match term::read_some(fd) {
                    Some(bytes) => buf.extend(bytes),
                    None => break, // the terminal has gone away
                }
            }
            let (colour, rest, held) = input::osc_replies(&buf);
            if let Some(c) = colour
                && a.background.is_none()
                && c != background
            {
                background = c;
                renderer.invalidate();
                cells = build_cells(mode, cw, palette, hue, bright, background, FADES);
            }
            let (found, rest, typed) = input::clicks(&rest);
            buf = [rest, held].concat();
            for (x, y) in found {
                let cx = (x - 1).div_euclid(cw as i64);
                let cy = if half { (y - 1) * 2 + 1 } else { y - 1 };
                if (0..pond.h as i64).contains(&cy) && (0..pond.w as i64).contains(&cx) {
                    pond.drop(cx, cy, radius);
                }
            }
            let colours = (palette, hue, bright);
            let previous_vignette = vignette;
            for ch in typed {
                match ch {
                    b'q' => break 'run,
                    b'+' | b'=' => hue = (hue + 15.0).rem_euclid(360.0),
                    b'-' | b'_' => hue = (hue - 15.0).rem_euclid(360.0),
                    b'[' => bright = (bright - 10).clamp(20, 200),
                    b']' => bright = (bright + 10).clamp(20, 200),
                    b')' => {
                        vignette = VIGNETTE_STOPS
                            .into_iter()
                            .find(|&v| v > vignette + 1e-9)
                            .unwrap_or(10.0);
                    }
                    b'(' => {
                        vignette = VIGNETTE_STOPS
                            .into_iter()
                            .rev()
                            .find(|&v| v < vignette - 1e-9)
                            .unwrap_or(0.0);
                    }
                    b'p' => {
                        palette = (palette + 1) % PALETTES.len();
                        hue = 0.0;
                    }
                    b'r' => rain = (rain + 1) % RAINS.len(),
                    b'e' => {
                        edges = edges.next();
                        pond.set_edges(edges);
                    }
                    _ => continue,
                }
                note = format!(
                    " palette {}  hue {}  brightness {}%  rain {}  edges {}  vignette {}",
                    PALETTES[palette].0,
                    hue as i64,
                    bright,
                    RAINS[rain].0,
                    edges.name(),
                    short(vignette)
                );
                note_until = now() + 2.5;
            }
            if colours != (palette, hue, bright) {
                cells = build_cells(mode, cw, palette, hue, bright, background, FADES);
                renderer.invalidate();
            }
            if previous_vignette != vignette {
                pond.set_pool(a.pool, vignette);
                renderer.invalidate();
            }
        }
        let t = now();
        if a.benchmark && t >= a.duration {
            break;
        }
        // After suspension, bound catch-up work so input is serviced again.
        sim = sim.max(t - 0.25);
        if a.benchmark && sample_at == 0. {
            pond.drop((pond.w / 2) as i64, (pond.h / 2) as i64, radius);
            sample_at = 0.5;
        }
        // Bound the batch even for very large --steps values.
        let mut batch = 0;
        while sim <= t && batch < 1024 {
            batch += 1;
            if a.benchmark && sim >= sample_at {
                pond.drop(rng.below(pond.w), rng.below(pond.h), radius);
                sample_at += 0.5;
            }
            // rain
            if RAINS[rain].0 == "drip" {
                if pond.dripping_paused() {
                    drip_at = sim + rng.uniform(0.4, 2.0); // wait for calm, then a short pause
                } else if sim >= drip_at {
                    let (x, y) = (rng.below(pond.w), rng.below(pond.h));
                    pond.drop(x, y, radius);
                    drip_at = sim + 1.0;
                }
            } else if RAINS[rain].1 > 0.0 && rng.random() < RAINS[rain].1 * physics {
                let (x, y) = (rng.below(pond.w), rng.below(pond.h));
                pond.drop(x, y, radius);
            }
            pond.step();
            sim += physics;
        }
        if sim <= t {
            sim = t + physics;
        }
        if a.benchmark {
            stats.simulation += now() - t;
        }
        if t < next {
            continue;
        }
        let skipped = ((t - next) / tick).floor();
        next += (skipped + 1.) * tick;
        let render_start = now();
        let status = if a.no_status {
            None
        } else if t < note_until {
            Some(note.as_str())
        } else if pond.quiet() {
            Some(HINT)
        } else {
            Some("")
        };
        let frame = renderer.render(&pond, &cells, status, cols, half, cw);
        let write_start = now();
        if a.benchmark {
            stats.generated += 1;
            stats.missed = stats.missed.saturating_add(skipped as usize);
            stats.rendering += write_start - render_start;
        }
        if !frame.is_empty() {
            if !write_all(libc::STDOUT_FILENO, frame.as_bytes()) {
                break;
            }
            if a.benchmark {
                let done = now();
                stats.writing += done - write_start;
                stats.written(done, frame.len());
            }
        }
        idle = !a.benchmark && rain == 0 && pond.settled() && t >= note_until;
    }
    let elapsed = now();
    drop(screen);
    drop(_cbreak);
    if a.benchmark {
        stats.report(elapsed);
    }
}
