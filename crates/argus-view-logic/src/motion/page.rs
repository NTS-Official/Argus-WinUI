//! The navigation storyboards used by WinUI's Frame.
use super::bezier;
use std::time::Duration;

pub const EXIT: Duration = Duration::from_millis(150);
pub const ENTER: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    Entrance,
    Return,
    FromLeft,
    FromRight,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub opacity: f32,
}

impl Pose {
    pub const REST: Self = Self {
        x: 0.,
        y: 0.,
        opacity: 1.,
    };
}

impl Transition {
    /// Sample the old page before the new page becomes visible. See the
    /// cases in WinUI's `ThemeTransitions.cpp` at 1b5b1a0c.
    pub fn leaving(self, elapsed: Duration) -> Pose {
        if elapsed.is_zero() {
            return Pose::REST;
        }
        let finished = elapsed >= EXIT;
        let t = if finished {
            1.
        } else {
            bezier(0.7, 0., 1., 0.5, elapsed.as_secs_f32() / EXIT.as_secs_f32())
        };
        match self {
            Self::Entrance => Pose {
                opacity: 1. - t,
                ..Pose::REST
            },
            Self::Return => Pose {
                y: 140. * t,
                opacity: if finished { 0. } else { 1. },
                ..Pose::REST
            },
            Self::FromLeft | Self::FromRight => Pose {
                x: self.direction() * -150. * t,
                opacity: if finished { 0. } else { 1. },
                ..Pose::REST
            },
        }
    }

    /// `elapsed` starts at the storyboard's discrete visibility change.
    pub fn entering(self, elapsed: Duration) -> Pose {
        if elapsed >= ENTER {
            return Pose::REST;
        }
        let left = if elapsed.is_zero() {
            1.
        } else {
            1. - bezier(
                0.1,
                0.9,
                0.2,
                1.,
                elapsed.as_secs_f32() / ENTER.as_secs_f32(),
            )
        };
        match self {
            Self::Entrance => Pose {
                y: 140. * left,
                ..Pose::REST
            },
            Self::Return => Pose {
                opacity: 1. - left,
                ..Pose::REST
            },
            Self::FromLeft | Self::FromRight => Pose {
                x: self.direction() * 200. * left,
                ..Pose::REST
            },
        }
    }

    fn direction(self) -> f32 {
        match self {
            Self::FromLeft => -1.,
            Self::FromRight => 1.,
            Self::Entrance | Self::Return => 0.,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ENTER, EXIT, Pose, Transition};
    use std::time::Duration;

    #[test]
    fn the_side_page_fades_in_place_before_entering_from_below() {
        let first = Transition::Entrance.leaving(Duration::ZERO);
        let middle = Transition::Entrance.leaving(EXIT / 2);
        let last = Transition::Entrance.leaving(EXIT);
        assert_eq!(first, Pose::REST);
        assert_eq!((middle.x, middle.y), (0., 0.));
        assert!((middle.opacity - 0.89143).abs() < 0.0001, "{middle:?}");
        assert_eq!(last.opacity, 0.);
        let incoming = Transition::Entrance.entering(Duration::ZERO);
        assert_eq!((incoming.x, incoming.y, incoming.opacity), (0., 140., 1.));
        assert_eq!(Transition::Entrance.entering(ENTER), Pose::REST);
    }

    #[test]
    fn back_slides_down_then_fades_the_previous_page_in_place() {
        let back = Transition::Return;
        assert_eq!(back.leaving(Duration::ZERO), Pose::REST);
        let middle = back.leaving(EXIT / 2);
        assert!((middle.y - 15.2).abs() < 0.01);
        assert_eq!(middle.opacity, 1.);
        assert_eq!(back.leaving(EXIT).opacity, 0.);
        assert_eq!(back.entering(Duration::ZERO).opacity, 0.);
        let arriving = back.entering(ENTER / 10);
        assert_eq!((arriving.x, arriving.y), (0., 0.));
        assert!((arriving.opacity - 0.58527).abs() < 0.0001);
        assert_eq!(back.entering(ENTER), Pose::REST);
    }

    #[test]
    fn the_top_page_slides_out_opposite_the_new_page() {
        for (transition, direction) in [(Transition::FromLeft, -1.), (Transition::FromRight, 1.)] {
            let halfway = transition.leaving(EXIT / 2);
            assert!((halfway.x + 16.285 * direction).abs() < 0.01, "{halfway:?}");
            assert_eq!(halfway.opacity, 1.);
            let last = transition.leaving(EXIT);
            assert_eq!((last.x, last.opacity), (-150. * direction, 0.));
            let incoming = transition.entering(Duration::ZERO);
            assert_eq!(
                (incoming.x, incoming.y, incoming.opacity),
                (200. * direction, 0., 1.)
            );
            let first_tenth = transition.entering(ENTER / 10);
            assert!(
                (first_tenth.x - 82.945 * direction).abs() < 0.01,
                "{first_tenth:?}"
            );
            assert_eq!(transition.entering(ENTER), Pose::REST);
        }
    }
}
