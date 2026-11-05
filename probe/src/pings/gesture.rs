//! The wheel's gesture (1.7.2-dev7, League of Legends' layout, the
//! author's mock design/pings/mock-wheel-league.png): one ring of eight
//! equal 45° slots around the wheel's centre. Pure; the wheel feeds it the
//! cursor each frame and asks what a release fires. No time enters a
//! selection: every threshold is a distance or an angle.
//!
//! - **The hub** ([`HUB`], the dead zone): inside it nothing is selected;
//!   a release there cancels.
//! - **The ring:** past the hub, at any distance, the selection is the slot
//!   whose 45° sector holds the cursor's direction from the wheel's centre
//!   ([`slot_at_degrees`]). Slot `n` is centred at `45° · n` in screen
//!   angles (y down, clockwise positive from right): 0 right, 1 down-right,
//!   2 down, 3 down-left, 4 left, 5 up-left, 6 up, 7 up-right. Even slots
//!   are the four main slots (personal), odd ones the four sub slots (team
//!   calls; `intent::Slot::RING`).
//!   Each sector runs from 22.5° before its centre (included) to 22.5°
//!   after it (excluded): a direction exactly on a boundary goes to the
//!   slot clockwise of it on screen.
//! - **A press near a screen edge** (the wheel moved inward, the press
//!   outside the hub): nothing is selected until the cursor has been inside
//!   the hub once, so the moved wheel never fires the side the press
//!   happened to sit on.
//! - The stroke's path is kept for its ink trail ([`Gesture::trail`]).
//!
//! Superseded 2026-11-05 (1.7.2-dev7): dev18 to 1.7.2-dev6's two-level
//! marking menu (design/marking-menu-reference.md): the ring 34..100 px in
//! two halves (right personal, left team), the fan's centre following the
//! cursor outward until a turn fixed the corner, and four fan slots in 72°
//! parts from that corner (`STRAIGHT`, `MOTION`, `SUB_DEAD`, `FAN_AT`).
//! Before that: dev17's fan opened 20 px past the rim; dev16's four fixed
//! slots by direction and its sub-menu of variants; dev15's sub-ring.

/// The hub's radius, screen pixels (the author's 26): the dead zone.
pub const HUB: f32 = 26.;
/// The ring's slots, in [`slot_at_degrees`] order.
pub const SLOTS: usize = 8;
/// One slot's sector (degrees).
pub const SECTOR: f32 = 360. / SLOTS as f32;
/// The trail keeps this many points (a stroke is short).
const TRAIL: usize = 64;

/// What the stroke selects now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    /// The hub (or an edge press not yet through it): a release cancels.
    Centre,
    /// A slot of the ring (0..8, see [`slot_at_degrees`]).
    Slot(usize),
}
impl Selection {
    pub fn slot(self) -> Option<usize> {
        match self {
            Selection::Slot(n) => Some(n),
            Selection::Centre => None,
        }
    }
}

/// Slot `n`'s centre angle (degrees, screen: y down, clockwise positive).
pub fn angle(n: usize) -> f32 {
    SECTOR * n as f32
}
/// The slot whose sector holds a direction at `degrees` (screen angles,
/// any value): `[centre - 22.5, centre + 22.5)`, so a boundary goes to the
/// slot clockwise of it.
pub fn slot_at_degrees(degrees: f32) -> usize {
    (((degrees + SECTOR / 2.) / SECTOR).floor() as i32).rem_euclid(SLOTS as i32) as usize
}

#[derive(Clone, Copy, Debug)]
pub struct Gesture {
    center: (f32, f32),
    /// The cursor has been inside the hub.
    through_hub: bool,
    selection: Selection,
    trail: [(f32, f32); TRAIL],
    trail_len: usize,
}

impl Gesture {
    /// A stroke that pressed at `press`, around the drawn centre `center`.
    pub fn new(press: (f32, f32), center: (f32, f32)) -> Self {
        let mut trail = [(0., 0.); TRAIL];
        trail[0] = press;
        Self {
            center,
            through_hub: (press.0 - center.0).hypot(press.1 - center.1) <= HUB,
            selection: Selection::Centre,
            trail,
            trail_len: 1,
        }
    }
    pub fn center(&self) -> (f32, f32) {
        self.center
    }
    pub fn selection(&self) -> Selection {
        self.selection
    }
    /// The stroke's path from the press point (for its ink trail).
    pub fn trail(&self) -> &[(f32, f32)] {
        &self.trail[..self.trail_len]
    }
    /// The cursor at `p`.
    pub fn update(&mut self, p: (f32, f32)) {
        let tail = self.trail[self.trail_len - 1];
        if (p.0 - tail.0).hypot(p.1 - tail.1) >= 4. {
            if self.trail_len == TRAIL {
                self.trail.copy_within(1.., 0);
                self.trail_len -= 1;
            }
            self.trail[self.trail_len] = p;
            self.trail_len += 1;
        }
        let (x, y) = (p.0 - self.center.0, p.1 - self.center.1);
        let r = x.hypot(y);
        self.through_hub |= r <= HUB;
        self.selection = if r <= HUB || !self.through_hub {
            Selection::Centre
        } else {
            Selection::Slot(slot_at_degrees(y.atan2(x).to_degrees()))
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const C: (f32, f32) = (500., 500.);
    fn run(points: &[(f32, f32)]) -> Gesture {
        let mut g = Gesture::new(C, C);
        for p in points {
            g.update((C.0 + p.0, C.1 + p.1));
        }
        g
    }
    fn stroke(points: &[(f32, f32)]) -> Selection {
        run(points).selection()
    }
    /// A point `r` from the centre at screen angle `degrees`.
    fn at(r: f32, degrees: f32) -> (f32, f32) {
        let a = degrees.to_radians();
        (r * a.cos(), r * a.sin())
    }
    #[test]
    fn each_direction_selects_its_slot_and_the_hub_nothing() {
        for n in 0..SLOTS {
            for r in [30., 100., 164., 400.] {
                for off in [0., -22., 22.] {
                    assert_eq!(
                        stroke(&[at(r, angle(n) + off)]),
                        Selection::Slot(n),
                        "slot {n} r {r} off {off}"
                    );
                }
            }
        }
        // Right, down-right, down, down-left, left, up-left, up, up-right.
        assert_eq!(stroke(&[(60., 0.)]), Selection::Slot(0));
        assert_eq!(stroke(&[(60., 60.)]), Selection::Slot(1));
        assert_eq!(stroke(&[(0., 60.)]), Selection::Slot(2));
        assert_eq!(stroke(&[(-60., 60.)]), Selection::Slot(3));
        assert_eq!(stroke(&[(-60., 0.)]), Selection::Slot(4));
        assert_eq!(stroke(&[(-60., -60.)]), Selection::Slot(5));
        assert_eq!(stroke(&[(0., -60.)]), Selection::Slot(6));
        assert_eq!(stroke(&[(60., -60.)]), Selection::Slot(7));
        // The dead zone: nothing, at its edge too.
        for p in [(0., 0.), (10., -10.), (26., 0.), (0., -26.), (-18., 18.)] {
            assert_eq!(stroke(&[p]), Selection::Centre, "{p:?}");
        }
        // Out to a slot and back into the hub: nothing again.
        assert_eq!(stroke(&[(0., -120.), (5., -5.)]), Selection::Centre);
    }
    #[test]
    fn a_boundary_goes_to_the_slot_clockwise_of_it() {
        for n in 0..SLOTS {
            let b = angle(n) - SECTOR / 2.;
            assert_eq!(slot_at_degrees(b), n, "boundary before {n}");
            assert_eq!(slot_at_degrees(b - 0.01), (n + SLOTS - 1) % SLOTS);
            assert_eq!(slot_at_degrees(b + 360.), n);
            assert_eq!(slot_at_degrees(b - 360.), n);
        }
        assert_eq!(slot_at_degrees(-67.5), 7, "up and up-right: up-right");
        assert_eq!(slot_at_degrees(-22.5), 0);
        assert_eq!(slot_at_degrees(22.5), 1);
        assert_eq!(slot_at_degrees(157.5), 4);
        assert_eq!(slot_at_degrees(180.), 4);
        assert_eq!(slot_at_degrees(-180.), 4, "atan2 gives -180 for (-1, -0)");
        assert_eq!(slot_at_degrees((-0f32).atan2(-1.).to_degrees()), 4);
    }
    #[test]
    fn a_press_outside_the_hub_selects_nothing_until_it_has_been_inside() {
        // The wheel moved inward from a press at the left edge: the press
        // is 160 px left of the centre.
        let mut g = Gesture::new((340., 500.), C);
        g.update((364., 500.));
        assert_eq!(g.selection(), Selection::Centre);
        g.update((470., 380.));
        assert_eq!(g.selection(), Selection::Centre, "not through the hub");
        g.update((505., 495.));
        g.update((500., 380.));
        assert_eq!(g.selection(), Selection::Slot(6), "through it: up");
        // The trail keeps the stroke from the press.
        let g = run(&[(0., -50.), (0., -100.), (0., -101.)]);
        assert_eq!(g.trail().len(), 3);
        assert_eq!(g.trail()[0], C);
    }
}
