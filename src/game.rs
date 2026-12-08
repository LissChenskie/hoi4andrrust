//! Deterministic game-time state, kept separate from rendering and input.

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct GameDate {
    pub year: u32,
    pub month: u8,
    pub day: u8,
}

impl GameDate {
    pub fn is_valid(self) -> bool {
        let end = match self.month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if is_leap_year(self.year) => 29,
            2 => 28,
            _ => return false,
        };
        self.year > 0 && self.year < u32::MAX && self.day > 0 && self.day <= end
    }

    pub const START: Self = Self {
        year: 1936,
        month: 1,
        day: 1,
    };

    pub fn advance_one_day(&mut self) {
        let days_in_month = match self.month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if is_leap_year(self.year) => 29,
            2 => 28,
            _ => {
                *self = Self::START;
                return;
            }
        };

        if self.day < days_in_month {
            self.day += 1;
        } else {
            self.day = 1;
            if self.month < 12 {
                self.month += 1;
            } else {
                self.month = 1;
                self.year += 1;
            }
        }
    }

    /// Predicted date for a construction project whose current daily
    /// factory allocation and speed remain unchanged.
    pub fn after_days(self, days: u32) -> Option<Self> {
        // Far-future predictions are not meaningful for the prototype and
        // should not stall a UI frame with millions of date operations.
        if days > 100_000 {
            return None;
        }
        let mut result = self;
        for _ in 0..days {
            result.advance_one_day();
        }
        Some(result)
    }

    pub fn display(self) -> String {
        format!("{:04}.{:02}.{:02}", self.year, self.month, self.day)
    }
}

fn is_leap_year(year: u32) -> bool {
    year % 400 == 0 || (year % 4 == 0 && year % 100 != 0)
}

/// Core simulation clock. Rendering code can read this state but does not own time rules.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GameState {
    pub date: GameDate,
    pub hour: u8,
    pub elapsed_hours: u64,
    pub paused: bool,
    /// Simulation speed 1..=5. Follows HOI4's `GAME_SPEED_SECONDS`
    /// (seconds per in-game hour) instead of an arbitrary day multiplier.
    pub speed: u8,
    #[serde(skip)]
    accumulator: f64,
}

impl Default for GameState {
    fn default() -> Self {
        Self {
            date: GameDate::START,
            hour: 0,
            elapsed_hours: 0,
            paused: true,
            speed: 1,
            accumulator: 0.0,
        }
    }
}

impl GameState {
    /// Limit catch-up after backgrounding the game. Work beyond one real
    /// second of lag is deliberately discarded instead of freezing the UI.
    pub const MAX_FRAME_DELTA: f32 = 1.0;
    /// Bound simulation work while retaining unfinished days for later frames.
    pub const HOURS_PER_DAY: u32 = 24;
    pub const MAX_HOURLY_TICKS_PER_FRAME: u32 = 192;
    pub const MAX_BACKLOG_HOURS: f64 = 768.0;
    /// HOI4 marks its top speed as unbounded (`GAME_SPEED_SECONDS` ends in 0.0).
    /// We request far more hours than any machine can simulate and let the
    /// per-frame budget cap the throughput, which reproduces the "as fast as
    /// the CPU allows" behaviour of the original game.
    pub const UNBOUNDED_HOURS_PER_SECOND: f64 = 384.0;
    /// Hard wall-clock ceiling for simulation work inside one rendered frame.
    /// At high speed the campaign can queue hundreds of hours; processing all
    /// of them in one frame froze the UI for tens of seconds. Unfinished hours
    /// stay in the bounded accumulator and are consumed by later frames.
    pub const MAX_SIMULATION_TIME_PER_FRAME: std::time::Duration =
        std::time::Duration::from_millis(10);

    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        if self.paused {
            // A pause must stop time at the moment it is pressed. Keeping the
            // scheduled-but-unrun hours would fast-forward them on resume.
            self.accumulator = 0.0;
        }
    }

    /// Game hours the selected speed asks for per real second.
    pub fn hours_per_second(&self) -> f64 {
        Self::hours_per_second_at(self.speed)
    }

    /// Seconds per in-game hour at each speed, exactly as in HOI4's
    /// `GAME_SPEED_SECONDS = { 2.0, 0.5, 0.2, 0.1, 0.0 }`: 0.5, 2, 5 and 10
    /// hours per real second for levels 1-4, unbound at level 5.
    fn hours_per_second_at(speed: u8) -> f64 {
        match speed {
            1 => 0.5,
            2 => 2.0,
            3 => 5.0,
            4 => 10.0,
            _ => Self::UNBOUNDED_HOURS_PER_SECOND,
        }
    }

    pub fn set_speed(&mut self, speed: u8) {
        let next = speed.clamp(1, 5);
        if next < self.speed {
            // Slowing down must take effect immediately. Without this cap, hours
            // queued while the CPU could not keep up at the old speed were burned
            // at the new speed, making the game run far faster than selected.
            let one_frame = Self::hours_per_second_at(next) / 60.0;
            self.accumulator = self.accumulator.min(one_frame);
        }
        self.speed = next;
    }

    /// Schedule whole hours, without advancing the calendar ahead of simulation.
    /// The session consumes these in order, committing each hour and midnight once.
    pub fn accumulate_hours(&mut self, delta_seconds: f32) -> u32 {
        if self.paused {
            // Time does not advance while paused, and hours left over from
            // before the pause must not be replayed on resume.
            self.accumulator = 0.0;
            return 0;
        }
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
            return 0;
        }

        let hours_per_second = Self::hours_per_second_at(self.speed);
        // Retain bounded unfinished work so a slow frame does not lose time.
        self.accumulator = (self.accumulator
            + f64::from(delta_seconds.min(Self::MAX_FRAME_DELTA)) * hours_per_second)
            .min(Self::MAX_BACKLOG_HOURS);
        // f32 frame durations can land just below an exact hour boundary.
        let ticks =
            ((self.accumulator + 1.0e-6).floor() as u32).min(Self::MAX_HOURLY_TICKS_PER_FRAME);
        self.accumulator = (self.accumulator - f64::from(ticks)).max(0.0);
        ticks
    }

    /// Give back whole hours that `accumulate_hours` handed out but that the frame
    /// had no time left to simulate. They stay in the queue in order, so no hour is
    /// lost or run twice. Cannot exceed the backlog cap: the hours were already
    /// inside it when they were taken out.
    pub fn return_hours(&mut self, hours: u32) {
        self.accumulator = (self.accumulator + f64::from(hours)).min(Self::MAX_BACKLOG_HOURS);
    }

    /// Return hours that the frame budget could not finish. They keep their
    /// place in the queue: the next frame consumes them before newer hours.
    pub fn requeue_hours(&mut self, hours: u32) {
        self.return_hours(hours);
    }

    /// Hours that are scheduled but not simulated yet (including the fraction).
    pub fn backlog_hours(&self) -> f64 {
        self.accumulator
    }

    /// Returns the completed day at midnight. Daily systems use THAT day's
    /// date for research penalties, including across month/year boundaries.
    pub fn advance_one_hour(&mut self) -> Option<GameDate> {
        self.elapsed_hours += 1;
        self.hour += 1;
        if self.hour < Self::HOURS_PER_DAY as u8 {
            return None;
        }
        self.hour = 0;
        let ended = self.date;
        self.date.advance_one_day();
        Some(ended)
    }

    pub fn display(&self) -> String {
        format!("{} {:02}:00", self.date.display(), self.hour)
    }
}

#[cfg(test)]
mod tests {
    use super::{GameDate, GameState};

    #[test]
    fn starts_at_hoi4_default_bookmark() {
        assert_eq!(GameState::default().date, GameDate::START);
        assert!(GameState::default().paused);
    }

    #[test]
    fn date_rolls_over_month_and_year() {
        let mut date = GameDate {
            year: 1936,
            month: 1,
            day: 31,
        };
        date.advance_one_day();
        assert_eq!(
            date,
            GameDate {
                year: 1936,
                month: 2,
                day: 1
            }
        );

        let mut date = GameDate {
            year: 1936,
            month: 12,
            day: 31,
        };
        date.advance_one_day();
        assert_eq!(
            date,
            GameDate {
                year: 1937,
                month: 1,
                day: 1
            }
        );
    }

    #[test]
    fn completion_date_prediction_advances_across_leap_february() {
        let day = GameDate {
            year: 1936,
            month: 2,
            day: 27,
        };
        assert_eq!(
            day.after_days(3),
            Some(GameDate {
                year: 1936,
                month: 3,
                day: 1
            })
        );
        assert_eq!(day.after_days(0), Some(day));
        assert_eq!(day.after_days(100_001), None);
    }

    #[test]
    fn handles_leap_years() {
        let mut leap = GameDate {
            year: 1936,
            month: 2,
            day: 28,
        };
        leap.advance_one_day();
        assert_eq!(leap.day, 29);
        leap.advance_one_day();
        assert_eq!(
            leap,
            GameDate {
                year: 1936,
                month: 3,
                day: 1
            }
        );

        let mut ordinary = GameDate {
            year: 1937,
            month: 2,
            day: 28,
        };
        ordinary.advance_one_day();
        assert_eq!(
            ordinary,
            GameDate {
                year: 1937,
                month: 3,
                day: 1
            }
        );
    }

    fn consume(game: &mut GameState, delta: f32) -> u32 {
        let hours = game.accumulate_hours(delta);
        for _ in 0..hours {
            game.advance_one_hour();
        }
        hours
    }

    #[test]
    fn hours_advance_only_when_unpaused_and_keep_existing_speed() {
        let mut game = GameState::default();
        assert_eq!(consume(&mut game, 1.0), 0);
        game.paused = false;
        game.set_speed(5);
        // Top speed asks for an unbounded rate; one unbounded "frame second"
        // still schedules exactly one day through the backlog cap.
        assert_eq!(consume(&mut game, 0.0625), 24);
        assert_eq!(game.hour, 0);
        assert_eq!(
            game.date,
            GameDate {
                year: 1936,
                month: 1,
                day: 2
            }
        );
        // Pausing stops time but must remember the selected speed.
        game.toggle_pause();
        assert_eq!(consume(&mut game, 0.0625), 0);
        game.toggle_pause();
        assert_eq!(consume(&mut game, 1.0 / 384.0), 1);
        assert_eq!(game.hour, 1);
    }

    #[test]
    fn scheduling_does_not_advance_calendar_before_simulation_runs() {
        let mut game = GameState::default();
        game.paused = false;
        game.set_speed(5);
        assert_eq!(game.accumulate_hours(0.0625), 24);
        assert_eq!(game.hour, 0);
        assert_eq!(game.date, GameDate::START);
        for _ in 0..23 {
            assert_eq!(game.advance_one_hour(), None);
        }
        assert_eq!(game.advance_one_hour(), Some(GameDate::START));
        assert_eq!(game.hour, 0);
        assert_eq!(game.elapsed_hours, 24);
    }

    #[test]
    fn hour_rollover_handles_leap_day_and_year_end() {
        let mut game = GameState::default();
        game.date = GameDate {
            year: 1936,
            month: 2,
            day: 28,
        };
        game.hour = 23;
        game.advance_one_hour();
        assert_eq!(
            game.date,
            GameDate {
                year: 1936,
                month: 2,
                day: 29
            }
        );
        game.date = GameDate {
            year: 1936,
            month: 12,
            day: 31,
        };
        game.hour = 23;
        game.advance_one_hour();
        assert_eq!(
            game.date,
            GameDate {
                year: 1937,
                month: 1,
                day: 1
            }
        );
        assert_eq!(game.display(), "1937.01.01 00:00");
    }

    #[test]
    fn each_speed_asks_for_its_documented_hours_per_second() {
        // HOI4 GAME_SPEED_SECONDS = {2.0, 0.5, 0.2, 0.1, 0.0}: seconds per
        // in-game hour, so 0.5 / 2 / 5 / 10 hours per second, unbound at 5.
        for (speed, expected) in [
            (1, 0.5),
            (2, 2.0),
            (3, 5.0),
            (4, 10.0),
            (5, GameState::UNBOUNDED_HOURS_PER_SECOND),
        ] {
            let mut game = GameState::default();
            game.paused = false;
            game.set_speed(speed);
            assert_eq!(game.hours_per_second(), expected);
            // A full second split into 60 frames must schedule that many hours,
            // independent of how the remainder is carried between frames.
            let mut total = 0_u32;
            for _ in 0..60 {
                total += game.accumulate_hours(1.0 / 60.0);
            }
            assert!(
                (f64::from(total) - expected).abs() <= 1.0,
                "speed {speed}: scheduled {total} h in one second, expected {expected}"
            );
        }
    }

    #[test]
    fn large_frame_spikes_keep_bounded_backlog() {
        let mut game = GameState::default();
        game.paused = false;
        game.set_speed(5);
        assert_eq!(consume(&mut game, 100.0), 192);
        assert_eq!(game.elapsed_hours, 192);
        // A 100 s hitch is clamped to one real second (384 h at speed 5);
        // the 192 hours that did not fit in this frame stayed queued.
        assert_eq!(game.backlog_hours(), 192.0);
    }

    #[test]
    fn pausing_discards_queued_hours_so_resume_does_not_fast_forward() {
        let mut game = GameState::default();
        game.paused = false;
        game.set_speed(5);
        assert_eq!(game.accumulate_hours(0.1), 38);
        game.toggle_pause();
        assert_eq!(game.backlog_hours(), 0.0);
        game.toggle_pause();
        assert_eq!(game.accumulate_hours(0.01), 3);
    }

    #[test]
    fn slowing_down_does_not_burn_hours_queued_at_a_higher_speed() {
        let mut game = GameState::default();
        game.paused = false;
        game.set_speed(5);
        assert_eq!(game.accumulate_hours(0.5), 192);
        game.return_hours(180);
        assert!(game.backlog_hours() >= 180.0);
        game.set_speed(1);
        let one_frame = 0.5 / 60.0;
        assert!(game.backlog_hours() <= one_frame + 1e-9);
        assert_eq!(game.accumulate_hours(0.01), 0);
    }

    #[test]
    fn requeued_hours_stay_ahead_of_newer_accumulation() {
        let mut game = GameState::default();
        game.paused = false;
        game.requeue_hours(10);
        assert_eq!(game.accumulate_hours(1.0e-6), 10);
        game.requeue_hours(3);
        game.requeue_hours(GameState::MAX_BACKLOG_HOURS as u32);
        assert_eq!(
            game.accumulate_hours(1.0e-6),
            GameState::MAX_HOURLY_TICKS_PER_FRAME
        );
    }

    #[test]
    fn frame_slicing_preserves_whole_hours() {
        let mut a = GameState::default();
        let mut b = GameState::default();
        a.paused = false;
        b.paused = false;
        a.set_speed(3);
        b.set_speed(3);
        for _ in 0..2 {
            consume(&mut a, 0.5);
        }
        for _ in 0..10 {
            consume(&mut b, 0.1);
        }
        assert_eq!(a.elapsed_hours, b.elapsed_hours);
        assert_eq!(a.hour, b.hour);
        assert_eq!(a.date, b.date);
    }

    #[test]
    fn rejects_invalid_deltas_without_changing_time() {
        let mut game = GameState::default();
        game.paused = false;
        for delta in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
            assert_eq!(consume(&mut game, delta), 0);
        }
        assert_eq!(game.date, GameDate::START);
        assert_eq!(game.elapsed_hours, 0);
    }
}
