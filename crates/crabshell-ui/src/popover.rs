//! [`PanelWindow::popover`]: a panel tied to an open signal, which moves
//! in and out, holds the keyboard while open, and closes on Escape or a
//! click elsewhere.

use std::rc::Rc;

use crabshell_reactive::Signal;

use crate::animation::{Easing, Transition};
use crate::cx::Cx;
use crate::geometry::Rect;
use crate::input::{Handler, run_isolated};
use crate::keyboard::{Key, KeyEvent};
use crate::prop::{IntoProp, Prop};
use crate::region::Region;
use crate::style::Style;
use crate::widgets::Stack;
use crate::window::{Edge, KeyboardFocus, PanelWindow};

/// How a [popover](PanelWindow::popover) moves in and out, and over
/// which transitions. Copy it into constants like a color.
///
/// ```
/// use crabshell_ui::{Edge, Reveal, Transition};
///
/// const DRAWER: Reveal = Reveal::slide(Edge::Left)
///     .enter(Transition::new(300))
///     .exit(Transition::new(0));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reveal {
  motion: Motion,
  /// How it moves in; [`Reveal::TRANSITION`] unless set.
  pub enter: Transition,
  /// How it moves out; [`Reveal::TRANSITION`] unless set. `cx.popover`
  /// keeps the panels for its time and delay after `open` turns false.
  pub exit: Transition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
  Slide(Edge),
  Pop,
}

impl Reveal {
  /// How long a popover takes to move in or out, and how, unless set.
  pub const TRANSITION: Transition = Transition::new(200).easing(Easing::OutCubic);

  /// Slides in from this edge of the panel, and back out over it.
  pub const fn slide(edge: Edge) -> Reveal {
    Reveal::with(Motion::Slide(edge))
  }

  /// Fades in while growing from 90% of its size, and back out.
  pub const fn pop() -> Reveal {
    Reveal::with(Motion::Pop)
  }

  const fn with(motion: Motion) -> Reveal {
    Reveal {
      motion,
      enter: Reveal::TRANSITION,
      exit: Reveal::TRANSITION,
    }
  }

  /// Moves in over `transition`; `Transition::new(0)` shows it at once.
  pub const fn enter(mut self, transition: Transition) -> Reveal {
    self.enter = transition;
    self
  }

  /// Moves out over `transition`; `Transition::new(0)` hides it at once.
  pub const fn exit(mut self, transition: Transition) -> Reveal {
    self.exit = transition;
    self
  }

  /// Moves in and out over `transition`.
  pub const fn transition(self, transition: Transition) -> Reveal {
    self.enter(transition).exit(transition)
  }
}

impl PanelWindow {
  /// Ties the panel to `open`: its content and style move in as `open`
  /// turns true, starting with the first frame drawn, and out as it turns
  /// false, as `reveal` says, over its `enter` and `exit` transitions. A
  /// panic in a `reveal` closure is logged as `<path>.reveal`, and the
  /// panel pops. While open it
  /// holds the keyboard, as [`KeyboardFocus::Exclusive`] unless
  /// [`keyboard_focus`](Self::keyboard_focus) says otherwise, and Escape
  /// writes `false`. It is its own [`focus_grab`](Self::focus_grab)
  /// unless given another, so where the compositor has
  /// `hyprland-focus-grab-v1` a click outside closes it. While closed it
  /// takes no keys and lets every click through.
  ///
  /// The window's style goes on a `Stack` around the child, which moves,
  /// so the child's path gains a `/Stack`. `cx.popover` shows such a panel
  /// only while it is open or moving out.
  pub fn popover(mut self, open: Signal<bool>, reveal: impl IntoProp<Reveal>) -> PanelWindow {
    self.popover = Some((open, reveal.into_prop()));
    self
  }
}

/// Turns `panel` into the popover its `popover` asked for, with the
/// signals and animation made under `cx`, the window's context.
pub(crate) fn mount(cx: &Cx, panel: &mut PanelWindow, path: &Rc<str>) {
  let Some((open, reveal)) = panel.popover.take() else {
    return;
  };
  let reveal = reveal.shared();
  let reveal = cx.memo(move || reveal()).named(format!("{path}.reveal"));
  let reveal = move || reveal.try_get().unwrap_or(Reveal::pop());
  let size = cx.signal(Rect::default());
  // Shut until the first layout, so the motion starts with the first frame.
  let shown = cx.animate(
    move || match open.get() && size.with(|size| size.width > 0.0) {
      true => 1.0,
      false => 0.0,
    },
    // Read as each move starts, after `open` changed.
    move || match open.get_untracked() {
      true => reveal().enter,
      false => reveal().exit,
    },
  );
  let style = panel.style.take().map(Prop::shared);
  let body = Stack::new().geometry(size).style(move || {
    let style = style.as_ref().map_or(Style::new(), |style| style());
    style.merge(motion(reveal(), shown.get(), size.get()))
  });
  panel.child = Some(Box::new(match panel.child.take() {
    Some(child) => body.child(child),
    None => body,
  }));

  let focus = panel.keyboard_focus.take().map(Prop::shared);
  panel.keyboard_focus = Some(
    (move || match open.get() {
      true => focus
        .as_ref()
        .map_or(KeyboardFocus::Exclusive, |focus| focus()),
      false => KeyboardFocus::None,
    })
    .into_prop(),
  );
  let mask = panel.hints.mask.take().map(Prop::shared);
  panel.hints.mask = Some(
    (move || match open.get() {
      true => mask.as_ref().and_then(|mask| mask()),
      false => Some(Region::empty()),
    })
    .into_prop(),
  );
  panel.hints.focus_grab.get_or_insert(open);
  let keys = panel.on_key.take();
  let path = Rc::clone(path);
  panel.on_key = Some(Rc::new(Handler::new(move |cx: &Cx, key: &KeyEvent| {
    if key.key == Key::Escape {
      if open.get_untracked() {
        open.set(false);
      }
      return true;
    }
    keys.as_ref().is_some_and(|keys| {
      run_isolated(&path, "on_key", Rc::clone(keys), |f| f(cx, key)) == Some(true)
    })
  })));
}

/// What `reveal` does to the panel `shown` of the way in, for a body of
/// `size`.
fn motion(reveal: Reveal, shown: f32, size: Rect) -> Style {
  let hidden = 1.0 - shown;
  let style = match reveal.motion {
    Motion::Slide(Edge::Top) => Style::new().translate(0.0, -hidden * size.height),
    Motion::Slide(Edge::Bottom) => Style::new().translate(0.0, hidden * size.height),
    Motion::Slide(Edge::Left) => Style::new().translate(-hidden * size.width, 0.0),
    Motion::Slide(Edge::Right) => Style::new().translate(hidden * size.width, 0.0),
    Motion::Pop => Style::new().opacity(shown).scale(0.9 + 0.1 * shown),
  };
  // Set again each frame, so a fade of its own would only lag behind.
  style.transition(Transition::new(0))
}
