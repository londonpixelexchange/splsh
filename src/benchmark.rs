//! Timings measured in the process. Terminal presentation is not observable.
#[derive(Default)]
pub struct Stats {
    pub simulation: f64,
    pub rendering: f64,
    pub writing: f64,
    pub generated: usize,
    pub missed: usize,
    bytes: usize,
    last: f64,
    intervals: Vec<f64>,
}

impl Stats {
    pub fn new(frames: usize) -> Self {
        Self {
            intervals: Vec::with_capacity(frames.min(1_000_000)),
            ..Self::default()
        }
    }

    pub fn written(&mut self, t: f64, bytes: usize) {
        if self.last != 0.0 {
            self.intervals.push((t - self.last) * 1000.0);
        }
        self.last = t;
        self.bytes += bytes;
    }

    pub fn report(&mut self, elapsed: f64) {
        let written = self.intervals.len() + usize::from(self.last != 0.);
        self.intervals.sort_unstable_by(f64::total_cmp);
        let pct = |p: usize| {
            self.intervals
                .get((p * self.intervals.len()).div_ceil(100).saturating_sub(1))
                .copied()
                .unwrap_or(0.)
        };
        eprintln!(
            "ANSI | {elapsed:.3} s | generated {} | written {written} ({:.2} fps) | displayed unknown | missed deadlines {}",
            self.generated,
            written as f64 / elapsed,
            self.missed
        );
        eprintln!(
            "Total ms: simulation {:.2} | rendering {:.2} | terminal writes {:.2}",
            self.simulation * 1e3,
            self.rendering * 1e3,
            self.writing * 1e3
        );
        eprintln!(
            "{:.0} bytes/written frame | {:.3} MB/s",
            self.bytes as f64 / written.max(1) as f64,
            self.bytes as f64 / elapsed / 1e6
        );
        if !self.intervals.is_empty() {
            eprintln!(
                "Write completion intervals (ms): p50 {:.2} | p95 {:.2} | p99 {:.2}",
                pct(50),
                pct(95),
                pct(99)
            );
        }
    }
}
