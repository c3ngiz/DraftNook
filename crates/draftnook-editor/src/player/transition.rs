//! How one view becomes the next one. Finished pictures are moved and faded, and nothing is
//! drawn again.

use std::sync::Arc;

use draftnook_doc::kurbo::{Size, Vec2};
use draftnook_doc::{Side, Transition, TransitionKind};

use super::Shown;

/// How far the old screen moves when the new one slides in, as a part of the stage.
const SLIDE: f64 = 0.3;

/// A transition that is running.
pub(super) struct Moving {
    pub(super) transition: Transition,
    /// What was visible before.
    pub(super) before: Vec<Shown>,
    /// Going back looks like the way there in reverse.
    pub(super) backwards: bool,
    /// Milliseconds since it started.
    pub(super) clock: f64,
}

impl Moving {
    pub(super) fn is_over(&self) -> bool {
        self.clock >= self.transition.duration
    }

    /// `now` is what stays visible at the end.
    pub(super) fn view(&self, now: &[Shown], stage: Size) -> Vec<Shown> {
        let time = self.clock / self.transition.duration;
        let done = self.transition.easing.at(time);
        match self.backwards {
            true => blend(now, &self.before, &self.transition, 1.0 - done, stage),
            false => blend(&self.before, now, &self.transition, done, stage),
        }
    }
}

/// `done` is how much of the way from `old` to `new` is done, usually from 0 to 1.
fn blend(old: &[Shown], new: &[Shown], how: &Transition, done: f64, stage: Size) -> Vec<Shown> {
    let same = old.iter().zip(new);
    let same = same.take_while(|(old, new)| old.node == new.node).count();
    let (gone, fresh) = (&old[same..], &new[same..]);
    let is_new_screen = same == 0;
    let faded = done.clamp(0.0, 1.0);
    let side = match how.from {
        Side::Left => Vec2::new(-stage.width, 0.0),
        Side::Right => Vec2::new(stage.width, 0.0),
        Side::Top => Vec2::new(0.0, -stage.height),
        Side::Bottom => Vec2::new(0.0, stage.height),
    };
    let mut view = vec![];
    for (old, new) in old.iter().zip(&new[..same]) {
        // Something on it changed.
        let fades = how.kind == TransitionKind::Dissolve && !Arc::ptr_eq(&old.scene, &new.scene);
        if fades {
            view.push(old.clone());
        }
        view.push(Shown {
            opacity: if fades { faded } else { new.opacity },
            // Otherwise, the old one would get dark, too.
            dim: if fades { 0.0 } else { new.dim },
            ..new.clone()
        });
    }
    view.extend(gone.iter().cloned().map(|mut shown| {
        let mut opacity = 1.0;
        match how.kind {
            // The new screen covers the old one.
            TransitionKind::Dissolve if is_new_screen => {}
            TransitionKind::Dissolve | TransitionKind::Instant => opacity = 1.0 - faded,
            // An overlay that nothing replaces.
            _ if fresh.is_empty() => shown.at += side * done,
            TransitionKind::Move => {}
            TransitionKind::Push => shown.at -= side * done,
            TransitionKind::Slide => {
                shown.at -= side * SLIDE * done;
                opacity = 1.0 - faded;
            }
        }
        shown.opacity *= opacity;
        shown.dim *= if is_new_screen { opacity } else { 1.0 - faded };
        shown
    }));
    view.extend(fresh.iter().cloned().map(|mut shown| {
        match how.kind.has_side() {
            true => shown.at += side * (1.0 - done),
            false => shown.opacity *= faded,
        }
        shown.dim *= faded;
        shown
    }));
    view
}

#[cfg(test)]
mod tests {
    use super::*;
    use draftnook_doc::kurbo::{Point, Rect};
    use draftnook_doc::{Easing, sample};

    const STAGE: Size = Size::new(100.0, 200.0);

    fn views() -> [Shown; 2] {
        let document = sample::cards(2);
        let page = &document.pages()[0];
        [0, 1].map(|index| Shown {
            node: page.children[index],
            scene: Arc::default(),
            area: Rect::from_origin_size((0.0, 0.0), STAGE),
            at: Point::ZERO,
            opacity: 1.0,
            dim: 0.0,
        })
    }

    #[test]
    fn a_transition_starts_with_the_old_and_ends_with_the_new_screen() {
        let [old, new] = views();
        // What is fully covered or outside of the stage cannot be seen.
        let visible = |view: Vec<Shown>| {
            let mut found = vec![];
            for shown in view {
                let is_inside = shown.at.x.abs() < STAGE.width && shown.at.y.abs() < STAGE.height;
                if shown.opacity == 1.0 && shown.at == Point::ZERO {
                    found.clear();
                }
                if shown.opacity > 0.0 && is_inside {
                    found.push((shown.node, shown.at, shown.opacity));
                }
            }
            found
        };
        for kind in [
            TransitionKind::Dissolve,
            TransitionKind::Move,
            TransitionKind::Push,
            TransitionKind::Slide,
        ] {
            for backwards in [false, true] {
                let mut moving = Moving {
                    transition: Transition {
                        kind,
                        easing: Easing::Spring(0.5),
                        ..Transition::default()
                    },
                    before: vec![old.clone()],
                    backwards,
                    clock: 0.0,
                };
                let now = [new.clone()];
                let start = visible(moving.view(&now, STAGE));
                assert_eq!(start, [(old.node, Point::ZERO, 1.0)], "{kind:?}");
                moving.clock = 300.0;
                assert!(moving.is_over());
                let end = visible(moving.view(&now, STAGE));
                assert_eq!(end, [(new.node, Point::ZERO, 1.0)], "{kind:?}");
            }
        }
    }

    #[test]
    fn the_screen_stays_while_an_overlay_moves() {
        let [screen, mut menu] = views();
        menu.dim = 1.0;
        let how = Transition {
            kind: TransitionKind::Move,
            from: Side::Bottom,
            ..Transition::default()
        };
        let view = blend(
            std::slice::from_ref(&screen),
            &[screen.clone(), menu],
            &how,
            0.5,
            STAGE,
        );
        assert_eq!(view[0].at, Point::ZERO);
        assert_eq!((view[1].at, view[1].dim), (Point::new(0.0, 100.0), 0.5));
    }
}
