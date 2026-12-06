//! Opt-in per-frame CPU profiler. It measures only our own work between
//! `begin_frame` and `end_frame`; time spent waiting for vsync inside
//! `next_frame().await` is deliberately excluded, so these numbers say where
//! the game spends CPU, not what the display refresh rate is.
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

const WINDOW: usize = 120;
const LOG_EVERY_FRAMES: u64 = 300;
/// A frame whose own CPU work exceeds this is written to `perf.log` at once,
/// with its per-phase breakdown. The 300-frame summary hides a single freeze.
const SLOW_FRAME_MS: f64 = 100.0;

/// Global switch for [`phase`]. One relaxed load when the profiler is off.
static PHASES_ENABLED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static PHASES: RefCell<Vec<(&'static str, f64)>> = const { RefCell::new(Vec::new()) };
}

/// Switch phase recording on or off without a `FrameProfiler` (performance probes).
#[cfg(test)]
pub fn set_phases_enabled(on: bool) {
    PHASES_ENABLED.store(on, Ordering::Relaxed);
}

/// Take what this thread recorded, summed per phase: (name, total ms, calls).
#[cfg(test)]
pub fn take_phase_totals() -> Vec<(&'static str, f64, u32)> {
    let drained = PHASES.with(|p| std::mem::take(&mut *p.borrow_mut()));
    let mut out: Vec<(&'static str, f64, u32)> = Vec::new();
    for (name, ms) in drained {
        match out.iter_mut().find(|e| e.0 == name) {
            Some(e) => {
                e.1 += ms;
                e.2 += 1;
            }
            None => out.push((name, ms, 1)),
        }
    }
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// Scoped timer for code deep inside the simulation, which has no access to the
/// `FrameProfiler`. Records on drop into a thread-local list that the main loop
/// drains with [`FrameProfiler::absorb_phases`]. Only the thread that created it
/// is measured, so worker threads of `parallel` are covered by the caller's phase.
pub struct Phase(Option<(&'static str, Instant)>);

pub fn phase(name: &'static str) -> Phase {
    if PHASES_ENABLED.load(Ordering::Relaxed) {
        Phase(Some((name, Instant::now())))
    } else {
        Phase(None)
    }
}

impl Drop for Phase {
    fn drop(&mut self) {
        if let Some((name, start)) = self.0.take() {
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            PHASES.with(|p| {
                let mut p = p.borrow_mut();
                // A runaway loop must not grow this without bound between frames.
                if p.len() < 65536 {
                    p.push((name, ms));
                }
            });
        }
    }
}

#[derive(Default)]
struct Section {
    name: &'static str,
    current: f64,
    recent: VecDeque<f64>,
}

pub struct FrameProfiler {
    pub enabled: bool,
    last: Instant,
    frame_start: Instant,
    sections: Vec<Section>,
    totals: VecDeque<f64>,
    frames: u64,
    /// Longest single frame seen since the profiler was switched on.
    worst_ever: f64,
}

impl Default for FrameProfiler {
    fn default() -> Self {
        let now = Instant::now();
        let enabled = std::env::var_os("HOI4_PROFILE").is_some_and(|v| v != "0");
        PHASES_ENABLED.store(enabled, Ordering::Relaxed);
        Self {
            enabled,
            last: now,
            frame_start: now,
            sections: Vec::new(),
            totals: VecDeque::new(),
            frames: 0,
            worst_ever: 0.0,
        }
    }
}

fn push(window: &mut VecDeque<f64>, value: f64) {
    if window.len() >= WINDOW {
        window.pop_front();
    }
    window.push_back(value);
}

fn mean(w: &VecDeque<f64>) -> f64 {
    if w.is_empty() {
        0.0
    } else {
        w.iter().sum::<f64>() / w.len() as f64
    }
}

fn max(w: &VecDeque<f64>) -> f64 {
    w.iter().copied().fold(0.0, f64::max)
}

/// Nearest-rank percentile of the window (`p` in 0..=100).
fn percentile(w: &VecDeque<f64>, p: f64) -> f64 {
    if w.is_empty() {
        return 0.0;
    }
    let mut v: Vec<f64> = w.iter().copied().collect();
    v.sort_by(f64::total_cmp);
    let rank = ((p / 100.0) * v.len() as f64).ceil() as usize;
    v[rank.clamp(1, v.len()) - 1]
}

impl FrameProfiler {
    pub fn toggle(&mut self) {
        self.enabled = !self.enabled;
        PHASES_ENABLED.store(self.enabled, Ordering::Relaxed);
        if !self.enabled {
            PHASES.with(|p| p.borrow_mut().clear());
        }
    }

    /// Move the phases recorded by [`phase`] this frame into the sections.
    /// Phase names should start with `sim.` so they sort apart from the
    /// frame-level marks and are not mistaken for additional frame time:
    /// they are already part of the enclosing `simulation` mark.
    pub fn absorb_phases(&mut self) {
        if !self.enabled {
            return;
        }
        let drained = PHASES.with(|p| std::mem::take(&mut *p.borrow_mut()));
        for (name, ms) in drained {
            self.add_ms(name, ms);
        }
    }

    pub fn begin_frame(&mut self) {
        if !self.enabled {
            return;
        }
        let now = Instant::now();
        self.frame_start = now;
        self.last = now;
        for s in &mut self.sections {
            s.current = 0.0;
        }
    }

    /// Attribute the time since the previous mark to `name`.
    pub fn mark(&mut self, name: &'static str) {
        if !self.enabled {
            return;
        }
        let now = Instant::now();
        let ms = now.duration_since(self.last).as_secs_f64() * 1000.0;
        self.last = now;
        self.add_ms(name, ms);
    }

    pub fn add_ms(&mut self, name: &'static str, ms: f64) {
        match self.sections.iter_mut().find(|s| s.name == name) {
            Some(s) => s.current += ms,
            None => self.sections.push(Section {
                name,
                current: ms,
                recent: VecDeque::new(),
            }),
        }
    }

    pub fn end_frame(&mut self) {
        if !self.enabled {
            return;
        }
        let total = self.frame_start.elapsed().as_secs_f64() * 1000.0;
        // Log a freeze before `finish_frame` resets the per-frame section values.
        if total > SLOW_FRAME_MS {
            self.append_slow_frame(total);
        }
        self.finish_frame(total);
        if self.frames % LOG_EVERY_FRAMES == 0 {
            self.append_log();
        }
    }

    fn append_slow_frame(&self, total: f64) {
        let mut rows: Vec<_> = self
            .sections
            .iter()
            .filter(|s| s.current > 0.5)
            .map(|s| (s.name, s.current))
            .collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("perf.log")
        {
            let _ = writeln!(f, "!!! SLOW FRAME #{}: {total:.1} ms", self.frames);
            for (name, ms) in rows {
                let _ = writeln!(f, "    {name:<28} {ms:10.2} ms");
            }
        }
    }

    fn append_log(&self) {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("perf.log")
        {
            let _ = writeln!(f, "--- frame {}\n{}", self.frames, self.report().join("\n"));
        }
    }

    pub fn finish_frame(&mut self, total_ms: f64) {
        for s in &mut self.sections {
            let value = std::mem::take(&mut s.current);
            push(&mut s.recent, value);
        }
        push(&mut self.totals, total_ms);
        self.worst_ever = self.worst_ever.max(total_ms);
        self.frames += 1;
    }

    /// Lines for the overlay and the log: average and worst over the last
    /// `WINDOW` frames, per section, sorted by average cost.
    pub fn report(&self) -> Vec<String> {
        let mut lines = vec![
            format!(
                "CPU/frame avg {:.2} ms, worst {:.2} ms (last {} frames)",
                mean(&self.totals),
                max(&self.totals),
                self.totals.len()
            ),
            format!(
                "median {:.2}  p95 {:.2}  p99 {:.2}  worst since start {:.2} ms",
                percentile(&self.totals, 50.0),
                percentile(&self.totals, 95.0),
                percentile(&self.totals, 99.0),
                self.worst_ever
            ),
        ];
        let mut rows: Vec<_> = self
            .sections
            .iter()
            .map(|s| {
                (
                    s.name,
                    mean(&s.recent),
                    max(&s.recent),
                    percentile(&s.recent, 95.0),
                )
            })
            .collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (name, avg, worst, p95) in rows {
            let mut line = String::new();
            let _ = write!(
                line,
                "{name:<14} avg {avg:6.2}  p95 {p95:7.2}  worst {worst:7.2}"
            );
            lines.push(line);
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on() -> FrameProfiler {
        FrameProfiler {
            enabled: true,
            ..FrameProfiler::default()
        }
    }

    #[test]
    fn averages_and_worst_are_reported_per_section_sorted_by_cost() {
        let mut p = on();
        for (sim, map) in [(1.0, 5.0), (3.0, 7.0)] {
            p.add_ms("sim", sim);
            p.add_ms("map", map);
            p.finish_frame(sim + map);
        }
        let r = p.report();
        assert!(
            r[0].contains("avg 8.00") && r[0].contains("worst 10.00"),
            "{r:?}"
        );
        assert!(
            r[2].starts_with("map") && r[2].contains("avg   6.00"),
            "{r:?}"
        );
        assert!(
            r[3].starts_with("sim") && r[3].contains("worst    3.00"),
            "{r:?}"
        );
    }

    #[test]
    fn window_is_bounded_and_disabled_profiler_records_nothing() {
        let mut p = on();
        for _ in 0..(WINDOW * 3) {
            p.add_ms("x", 1.0);
            p.finish_frame(1.0);
        }
        assert_eq!(p.totals.len(), WINDOW);
        let mut off = FrameProfiler {
            enabled: false,
            ..FrameProfiler::default()
        };
        off.mark("x");
        off.end_frame();
        assert!(off.sections.is_empty() && off.totals.is_empty());
    }

    #[test]
    fn percentiles_use_nearest_rank() {
        let w: VecDeque<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentile(&w, 50.0), 50.0);
        assert_eq!(percentile(&w, 95.0), 95.0);
        assert_eq!(percentile(&w, 99.0), 99.0);
        assert_eq!(percentile(&w, 100.0), 100.0);
        assert_eq!(percentile(&VecDeque::new(), 99.0), 0.0);
        let one: VecDeque<f64> = VecDeque::from([7.0]);
        assert_eq!(percentile(&one, 99.0), 7.0);
    }

    #[test]
    fn phases_are_recorded_only_while_enabled_and_drained_into_sections() {
        // The phase list is thread-local, so this test cannot disturb others;
        // the enable flag is global, hence both halves live in one test.
        let mut off = FrameProfiler {
            enabled: false,
            ..FrameProfiler::default()
        };
        PHASES_ENABLED.store(false, Ordering::Relaxed);
        drop(phase("sim.test_off"));
        off.absorb_phases();
        assert!(off.sections.is_empty());

        let mut p = on();
        PHASES_ENABLED.store(true, Ordering::Relaxed);
        drop(phase("sim.test_on"));
        p.absorb_phases();
        assert!(p.sections.iter().any(|s| s.name == "sim.test_on"));
        // Drained: nothing is counted twice.
        p.absorb_phases();
        assert_eq!(p.sections.len(), 1);
        PHASES_ENABLED.store(false, Ordering::Relaxed);
    }
}
