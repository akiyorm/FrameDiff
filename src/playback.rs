use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const SCRUB_INTERVAL: Duration = Duration::from_millis(60);
pub const PLAYBACK_SPEEDS: [f64; 8] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

#[derive(Clone, Copy)]
pub enum Direction {
    Previous,
    Next,
}

impl Direction {
    pub fn offset(self, frames_per_second: f64) -> f64 {
        (match self {
            Self::Previous => -1.0,
            Self::Next => 1.0,
        }) / frames_per_second
    }
}

pub struct Step {
    pub reference: u64,
    pub fallback: f64,
}

pub struct Playback {
    pub playing: bool,
    pub muted: bool,
    pub revision: u64,
    pub step: Option<Step>,
    position: f64,
    started: Option<Instant>,
    speed: f64,
    scrubbing: bool,
    seek_pending: bool,
    last_seek: Option<Instant>,
    steps: VecDeque<Direction>,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            playing: false,
            muted: true,
            revision: 0,
            step: None,
            position: 0.0,
            started: None,
            speed: 1.0,
            scrubbing: false,
            seek_pending: false,
            last_seek: None,
            steps: VecDeque::new(),
        }
    }
}

impl Playback {
    pub fn position(&self, now: Instant) -> f64 {
        self.position
            + self.started.map_or(0.0, |start| {
                now.saturating_duration_since(start).as_secs_f64() * self.speed
            })
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: f64, now: Instant) {
        let speed = speed.clamp(
            PLAYBACK_SPEEDS[0],
            PLAYBACK_SPEEDS[PLAYBACK_SPEEDS.len() - 1],
        );
        if speed != self.speed {
            self.position = self.position(now);
            if self.started.is_some() {
                self.started = Some(now);
            }
            self.speed = speed;
        }
    }

    pub fn is_running(&self) -> bool {
        self.started.is_some()
    }

    pub fn set_running(&mut self, running: bool, now: Instant) {
        if running {
            self.started.get_or_insert(now);
        } else {
            self.position = self.position(now);
            self.started = None;
        }
    }

    pub fn toggle(&mut self, now: Instant) {
        self.playing = !self.playing;
        if !self.playing {
            self.set_running(false, now);
        }
    }

    pub fn scrub(&mut self, position: f64, dragging: bool) {
        self.started = None;
        self.position = position;
        self.scrubbing = dragging;
        self.seek_pending = true;
        self.steps.clear();
        self.step = None;
    }

    pub fn flush_seek(&mut self, now: Instant) -> Option<Duration> {
        if !self.seek_pending {
            return None;
        }
        if self.scrubbing
            && let Some(last) = self.last_seek
        {
            let delay = SCRUB_INTERVAL.saturating_sub(now.saturating_duration_since(last));
            if !delay.is_zero() {
                return Some(delay);
            }
        }
        self.revision += 1;
        self.last_seek = Some(now);
        self.seek_pending = false;
        None
    }

    pub fn seek_pending(&self) -> bool {
        self.seek_pending
    }

    pub fn wants_clock(&self) -> bool {
        self.playing
            && !self.scrubbing
            && !self.seek_pending
            && self.steps.is_empty()
            && self.step.is_none()
    }

    pub fn queue_step(&mut self, direction: Direction, now: Instant) {
        self.playing = false;
        self.set_running(false, now);
        self.steps.push_back(direction);
    }

    pub fn take_step(&mut self) -> Option<Direction> {
        self.steps.pop_front()
    }

    pub fn finish_step(&mut self, position: f64) {
        self.step = None;
        self.position = position;
    }
}

pub fn timestamp(position: f64) -> String {
    let seconds = position as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_speed_preserves_the_playhead_and_clamps_to_the_supported_range() {
        let start = Instant::now();
        let mut playback = Playback::default();
        playback.set_running(true, start);
        playback.set_speed(3.0, start + Duration::from_secs(2));
        assert_eq!(playback.speed(), 2.0);
        assert_eq!(playback.position(start + Duration::from_secs(2)), 2.0);
        assert_eq!(playback.position(start + Duration::from_secs(3)), 4.0);

        playback.set_running(false, start + Duration::from_secs(3));
        playback.set_speed(0.0, start + Duration::from_secs(4));
        assert_eq!(playback.speed(), 0.25);
        assert_eq!(playback.position(start + Duration::from_secs(5)), 4.0);
        playback.set_running(true, start + Duration::from_secs(5));
        assert_eq!(playback.position(start + Duration::from_secs(9)), 5.0);
    }

    #[test]
    fn scrubbing_coalesces_drag_updates_and_flushes_the_release() {
        let start = Instant::now();
        let mut playback = Playback::default();
        playback.toggle(start);
        playback.set_running(true, start);
        playback.scrub(3.0, true);
        assert_eq!(playback.flush_seek(start), None);
        assert_eq!(playback.revision, 1);

        playback.scrub(8.0, true);
        assert_eq!(
            playback.flush_seek(start + Duration::from_millis(20)),
            Some(Duration::from_millis(40))
        );
        assert_eq!(playback.revision, 1);
        assert_eq!(playback.position(start), 8.0);
        assert!(!playback.wants_clock());

        playback.scrub(9.0, false);
        assert_eq!(playback.flush_seek(start + Duration::from_millis(30)), None);
        assert_eq!(playback.revision, 2);
        assert_eq!(playback.position(start), 9.0);
        assert!(playback.wants_clock());
    }
}
