use std::time::{Duration, Instant};

pub const WINDOW: Duration = Duration::from_secs(240);

#[derive(Default)]
pub struct Charge {
    level: Option<u8>,
    rose: Option<Instant>,
}

impl Charge {
    pub fn observe(&mut self, level: Option<u8>, now: Instant) {
        match (self.level, level) {
            (Some(old), Some(new)) if new > old => self.rose = Some(now),
            (Some(old), Some(new)) if new < old => self.rose = None,
            (_, None) => self.rose = None,
            _ => {}
        }
        self.level = level;
    }

    pub fn charging(&self, now: Instant) -> bool {
        self.rose.is_some_and(|t| now.duration_since(t) < WINDOW)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rising_level_means_charging_until_it_stalls() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let mut c = Charge::default();
        c.observe(Some(82), t);
        assert!(!c.charging(t));
        c.observe(Some(83), t + s(11));
        assert!(c.charging(t + s(11)));
        c.observe(Some(83), t + s(60));
        assert!(c.charging(t + s(60)));
        assert!(!c.charging(t + s(11) + WINDOW));
    }

    #[test]
    fn a_drop_or_a_lost_reading_clears_it() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let mut c = Charge::default();
        c.observe(Some(50), t);
        c.observe(Some(51), t + s(5));
        c.observe(Some(50), t + s(10));
        assert!(!c.charging(t + s(10)));
        c.observe(Some(51), t + s(15));
        c.observe(None, t + s(20));
        assert!(!c.charging(t + s(20)));
        c.observe(Some(52), t + s(25));
        assert!(!c.charging(t + s(25)));
    }
}
