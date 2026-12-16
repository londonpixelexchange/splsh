//! Checks that splsh draws exactly what pypond.py, the Python original, drew.
//! The fixtures in tests/fixtures were written by pypond.py.

use crate::colour::{FADES, Mode, PALETTES, build_cells};
use crate::pond::{Edges, Pond};

/// 64-bit FNV-1a, as the fixture script used.
fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[test]
fn water_matches_pypond() {
    let text = include_str!("../tests/fixtures/levels.txt");
    let mut lines = text.lines();
    let mut cases = 0;
    while let Some(header) = lines.next() {
        let f: Vec<&str> = header.split(' ').collect();
        let (edges, pool, vignette, peak) = (
            Edges::from_name(f[0]),
            f[1].parse().unwrap(),
            f[2].parse().unwrap(),
            f[3].parse::<f64>().unwrap(),
        );
        let mut p = Pond::new(37, 23, 0.98, edges);
        p.set_pool(pool, vignette);
        p.drop(5, 6, 4.5);
        p.drop(30, 2, 2.5);
        p.drop(-2, 22, 4.5);
        for _ in 0..50 {
            p.step();
        }
        p.drop(18, 11, 4.5);
        for _ in 0..17 {
            p.step();
        }
        let want: Vec<Vec<usize>> = (0..23)
            .map(|_| {
                lines
                    .next()
                    .unwrap()
                    .split(' ')
                    .map(|n| n.parse().unwrap())
                    .collect()
            })
            .collect();
        let mut levels = Vec::new();
        p.levels(&mut levels);
        assert_eq!(levels.chunks(p.w).collect::<Vec<_>>(), want, "{header}");
        assert!(
            (p.peak() - peak).abs() < 1e-9,
            "{header}: peak {}",
            p.peak()
        );
        cases += 1;
    }
    assert_eq!(cases, 12);
}

#[test]
fn colour_tables_match_pypond() {
    let text = include_str!("../tests/fixtures/cells.txt");
    let mut cases = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let mode = match f[0] {
            "24bit" => Mode::TrueColour,
            "256" => Mode::C256,
            _ => Mode::Ascii,
        };
        let palette = PALETTES.iter().position(|(n, _)| *n == f[2]).unwrap();
        let n = |i: usize| f[i].parse::<f64>().unwrap();
        let cells = build_cells(
            mode,
            f[1].parse().unwrap(),
            palette,
            n(3),
            f[4].parse().unwrap(),
            (n(5) as u8, n(6) as u8, n(7) as u8),
            FADES,
        );
        let mut joined = String::new();
        for c in &cells {
            joined.push_str(&format!("{}\0{}\0{}\n", c.bg, c.text, c.fg));
        }
        assert_eq!(
            fnv(joined.as_bytes()),
            f[8].parse::<u64>().unwrap(),
            "{line}"
        );
        cases += 1;
    }
    assert_eq!(cases, 432);
}
