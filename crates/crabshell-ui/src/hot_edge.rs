//! [`HotEdge`]: a one-pixel strip along an output's edge that runs a
//! handler when the pointer touches that edge, and
//! [`PanelWindow::reserve_edge`], a strip that only holds space.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use crabshell_reactive::{Owner, untrack};

use crate::cx::Cx;
use crate::input::{ClickHandler, Handler, run_isolated};
use crate::prop::{IntoProp, Prop};
use crate::region::Region;
use crate::widgets::Spacer;
use crate::window::{Anchors, Edge, Layer, Margins, Output, PanelWindow};

/// A transparent strip one logical pixel thick along an edge of an
/// output that runs [`on_enter`](Self::on_enter) when the pointer touches
/// that edge, as a dashboard that opens from the top of the screen wants.
///
/// It reserves no space, ignores other panels' zones so it lies on the
/// edge itself, sits in the overlay layer and takes no keys. It takes
/// clicks only on its one pixel. While the pointer is elsewhere, nothing
/// wakes. [`window`](Self::window) gives the `PanelWindow`, so return it
/// from `per_output` beside the bar.
///
/// The window may take a child, such as a visible handle or the drawer
/// the edge opens, and grow to hold it with `.width` or `.height`: the
/// pointer anywhere on the window counts as on the edge, whatever is
/// under it, so [`on_leave`](Self::on_leave) runs only once it leaves
/// the drawer too. A popup or another window over it counts as leaving.
/// On Hyprland, a strip that appears or grows under a pointer that isn't
/// moving runs nothing until the pointer moves, since Hyprland sends no
/// enter for it.
///
/// ```
/// use std::time::Duration;
/// use crabshell_ui::{Cx, Edge, HotEdge, Output, PanelWindow};
///
/// fn dashboard_edge(cx: &Cx, output: &Output) -> PanelWindow {
///     let open = cx.signal(false);
///     HotEdge::new(output, Edge::Top)
///         .dwell(Duration::from_millis(150))
///         .span((600, 720))
///         .on_enter(move |_| open.set(true))
///         .on_leave(move |_| open.set(false))
///         .window(cx)
/// }
/// ```
pub struct HotEdge {
  output: Output,
  edge: Edge,
  dwell: Option<Prop<Duration>>,
  span: Option<Prop<(u32, u32)>>,
  close_delay: Option<Prop<Duration>>,
  enabled: Option<Prop<bool>>,
  on_enter: Option<ClickHandler>,
  on_leave: Option<ClickHandler>,
}

impl HotEdge {
  /// A strip along `edge` of `output`, the whole edge long, that fires as
  /// soon as the pointer touches it.
  pub fn new(output: &Output, edge: Edge) -> HotEdge {
    HotEdge {
      output: output.clone(),
      edge,
      dwell: None,
      span: None,
      close_delay: None,
      enabled: None,
      on_enter: None,
      on_leave: None,
    }
  }

  /// How long the pointer must stay on the edge before `on_enter` runs; 0,
  /// the default, runs it at once. Leaving sooner runs nothing. Read as
  /// the pointer arrives.
  pub fn dwell(mut self, delay: impl IntoProp<Duration>) -> HotEdge {
    self.dwell = Some(delay.into_prop());
    self
  }

  /// Covers only `(start, length)` of the edge, in logical pixels from its
  /// left or top end, instead of all of it.
  pub fn span(mut self, span: impl IntoProp<(u32, u32)>) -> HotEdge {
    self.span = Some(span.into_prop());
    self
  }

  /// How long the pointer must stay off the window before `on_leave`
  /// runs; 0, the default, runs it at once. Coming back sooner keeps the
  /// touch, so neither handler runs again, as a drawer that shouldn't
  /// close when the pointer slips off for a moment wants. Read as the
  /// pointer leaves.
  pub fn close_delay(mut self, delay: impl IntoProp<Duration>) -> HotEdge {
    self.close_delay = Some(delay.into_prop());
    self
  }

  /// While `false`, the window lets the pointer through to whatever is
  /// under it and starts nothing: a dwell under way stops, and a touch
  /// that ran `on_enter` ends as a leave does, after the close delay.
  /// `true` by default. A `.mask` set on the window afterwards replaces
  /// the empty one it sets.
  pub fn enabled(mut self, enabled: impl IntoProp<bool>) -> HotEdge {
    self.enabled = Some(enabled.into_prop());
    self
  }

  /// Runs `handler` each time the pointer arrives on the edge and stays
  /// for the dwell. It runs again only after the pointer leaves and comes
  /// back. A panic is logged as `PanelWindow[<output>].on_enter` and turns
  /// the handler off.
  pub fn on_enter(mut self, handler: impl Fn(&Cx) + 'static) -> HotEdge {
    self.on_enter = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` when the pointer leaves the window after `on_enter`
  /// ran for that touch, once per touch, as closing a drawer wants. A
  /// touch shorter than the dwell runs neither. A panic is logged as
  /// `PanelWindow[<output>].on_leave` and turns the handler off.
  pub fn on_leave(mut self, handler: impl Fn(&Cx) + 'static) -> HotEdge {
    self.on_leave = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// The strip's window, whose settings may be changed further, such as
  /// `.layer(Layer::Top)` to stay under fullscreen windows, or given a
  /// child and a size. Its namespace is `crabshell-hot-edge`.
  pub fn window(self, cx: &Cx) -> PanelWindow {
    let HotEdge {
      output,
      edge,
      dwell,
      span,
      close_delay,
      enabled,
      on_enter,
      on_leave,
    } = self;
    let path: Rc<str> = format!("PanelWindow[{}]", output.name()).into();
    // The user's closures run only in these memos: a panic is logged with
    // the window's path, and the last value stays.
    let dwell = dwell.map(|dwell| {
      let dwell = dwell.shared();
      cx.memo(move || dwell()).named(format!("{path}.dwell"))
    });
    let span = span.map(|span| {
      let span = span.shared();
      cx.memo(move || span()).named(format!("{path}.span"))
    });
    let span = move || span.and_then(|span| span.try_with(|span| *span));
    let close_delay = close_delay.map(|delay| {
      let delay = delay.shared();
      cx.memo(move || delay())
        .named(format!("{path}.close_delay"))
    });
    let enabled = enabled.map(|enabled| {
      let enabled = enabled.shared();
      cx.memo(move || enabled()).named(format!("{path}.enabled"))
    });
    // A panic leaves it on: an edge that can't say is one the user set.
    let enabled = move || {
      enabled
        .and_then(|enabled| enabled.try_get())
        .unwrap_or(true)
    };

    let touching = cx.signal(false);
    let parent = cx.clone();
    let armed: Rc<Cell<Option<Owner>>> = Rc::default();
    // The close delay's context, while the pointer is away for it.
    let closing_now = Rc::new(Held::default());
    // Whether `on_enter` ran for this touch, so `on_leave` pairs with it.
    let entered = Rc::new(Cell::new(false));
    let (leave_path, left) = (Rc::clone(&path), Rc::clone(&entered));
    let entered_now = Rc::clone(&entered);
    let leave = Rc::new(move |cx: &Cx| {
      if left.replace(false)
        && let Some(handler) = &on_leave
      {
        untrack(|| run_isolated(&leave_path, "on_leave", Rc::clone(handler), |f| f(cx)));
      }
    });
    let fire = Rc::new(move |cx: &Cx| {
      entered.set(true);
      if let Some(handler) = &on_enter {
        run_isolated(&path, "on_enter", Rc::clone(handler), |f| f(cx));
      }
    });
    cx.effect(move || {
      let touching = touching.get() && enabled();
      if let Some(owner) = armed.take() {
        owner.dispose();
      }
      if !touching {
        if !entered_now.get() {
          return;
        }
        let delay = close_delay.and_then(|delay| untrack(|| delay.try_get()));
        match delay.filter(|delay| !delay.is_zero()) {
          None => leave(&parent),
          // Already waiting: the first leave's delay counts.
          Some(_) if closing_now.has() => {}
          // A context per leave, freed once it ran or the pointer is back.
          Some(delay) => {
            let scope = parent.child();
            let (at, leave, closing) = (parent.clone(), Rc::clone(&leave), Rc::clone(&closing_now));
            scope.after(delay, move || {
              leave(&at);
              closing.free();
            });
            closing_now.hold(scope.owner());
          }
        }
        return;
      }
      // Back before the close delay ran out: the touch goes on.
      if closing_now.free() && entered_now.get() {
        return;
      }
      untrack(|| {
        let delay = dwell.and_then(|dwell| dwell.try_with(|delay| *delay));
        match delay.filter(|delay| !delay.is_zero()) {
          None => fire(&parent),
          // A context per touch, so leaving frees its timer.
          Some(delay) => {
            let scope = parent.child();
            let (at, fire) = (scope.clone(), Rc::clone(&fire));
            scope.after(delay, move || fire(&at));
            armed.set(Some(scope.owner()));
          }
        }
      });
    });

    // 0 along the edge lets the compositor stretch it between both ends.
    let length = move || span().map_or(0, |(_, length)| length);
    let mut strip = PanelWindow::new(&output)
      .anchors(move || anchors(edge, span().is_some()))
      .margins(move || {
        let start = span().map_or(0, |(start, _)| i32::try_from(start).unwrap_or(i32::MAX));
        match edge {
          Edge::Top | Edge::Bottom => Margins::new(0, 0, 0, start),
          Edge::Left | Edge::Right => Margins::new(start, 0, 0, 0),
        }
      })
      .exclusive_zone(-1)
      .layer(Layer::Overlay)
      .namespace(String::from("crabshell-hot-edge"))
      .mask(move || (!enabled()).then(Region::empty))
      .child(Spacer::new());
    // Read off the window, not a widget, so a child the config gives it
    // can't take the detection away.
    strip.pointer_inside = Some(touching);
    match edge {
      Edge::Top | Edge::Bottom => strip.width(length).height(1),
      Edge::Left | Edge::Right => strip.width(1).height(length),
    }
  }
}

impl PanelWindow {
  /// A transparent panel that keeps `px` logical pixels along `edge` of
  /// `output` clear of other windows, as a frame drawn by overlay
  /// windows wants, without an empty window of that size. It is one
  /// pixel thick, in the bottom layer, takes no clicks or keys, and its
  /// namespace is `crabshell-reserve`. Return it from `per_output` beside
  /// the bar; `px` takes a value or a closure.
  pub fn reserve_edge(output: &Output, edge: Edge, px: impl IntoProp<u32>) -> PanelWindow {
    let px = px.into_prop().shared();
    let panel = PanelWindow::new(output)
      .anchors(anchors(edge, false))
      .exclusive_zone(move || i32::try_from(px()).unwrap_or(i32::MAX))
      .layer(Layer::Bottom)
      .namespace(String::from("crabshell-reserve"))
      .mask(Some(Region::empty()))
      .child(Spacer::new());
    match edge {
      Edge::Top | Edge::Bottom => panel.height(1),
      Edge::Left | Edge::Right => panel.width(1),
    }
  }
}

/// The anchors of a strip along `edge`: both ends of the edge, or only the
/// left or top one when it covers a span.
fn anchors(edge: Edge, span: bool) -> Anchors {
  let start = match edge {
    Edge::Top | Edge::Bottom => Edge::Left,
    Edge::Left | Edge::Right => Edge::Top,
  };
  let end = match edge {
    Edge::Top | Edge::Bottom => Edge::Right,
    Edge::Left | Edge::Right => Edge::Bottom,
  };
  match span {
    true => edge | start,
    false => edge | start | end,
  }
}

/// A context held for one wait, freed when it ends or is called off.
#[derive(Default)]
struct Held(Cell<Option<Owner>>);

impl Held {
  fn hold(&self, owner: Owner) {
    self.free();
    self.0.set(Some(owner));
  }

  fn has(&self) -> bool {
    let owner = self.0.take();
    let has = owner.is_some();
    self.0.set(owner);
    has
  }

  /// Frees the context held, if any, and says whether there was one.
  fn free(&self) -> bool {
    self.0.take().map(Owner::dispose).is_some()
  }
}
