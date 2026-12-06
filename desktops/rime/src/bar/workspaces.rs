//! Arch mark (opens the notification center) + workspace dots: empty = ring,
//! occupied = filled, focused = a blue pill that stretches in with a spring.

use crabshell::prelude::*;

use crate::components::{Grow, Island, glyph, hit_area};
use crate::theme::{self, Theme};
use crate::ui::{Panel, Ui};

/// A numbered workspace's number; `None` for named and special ones.
fn ws_num(w: &HyprlandWorkspace) -> Option<u32> {
  w.number().map(|n| n as u32)
}

pub fn island(cx: &Cx, output: &Output) -> (Memo<Option<Rect>>, Memo<f32>) {
  let (t, ui) = (Theme::get(cx), Ui::get(cx));
  let workspaces = cx.hyprland().workspaces();
  let occupied_nums = cx.memo(move || {
    workspaces.with(|all| {
      all
        .iter()
        .filter(|w| w.windows > 0)
        .filter_map(ws_num)
        .collect::<Vec<_>>()
    })
  });
  let focused = cx.memo(move || workspaces.with(|all| all.iter().find(|w| w.focused).and_then(ws_num)));
  let count = cx.memo(move || {
    occupied_nums
      .with(|n| n.iter().copied().max().unwrap_or(0))
      .max(focused.get().unwrap_or(0))
      .clamp(5, 10)
  });

  Island::new(Grow::Left)
    .side(Edge::Left, || theme::GAP)
    .padding(10.0)
    .spacing(6)
    .lit(move || ui.is_open(Panel::Notifs))
    .build(cx, output, move |cx, _| {
      Row::new()
        .child(distro_mark(cx, ui))
        .child(Row::new().align(Align::Center).children_keyed(
          move || (1..=count.get()).collect::<Vec<u32>>(),
          |n| *n,
          move |cx, num| {
            let num = num.get_untracked();
            slot(
              cx,
              t,
              num,
              move || focused.get() == Some(num),
              move || occupied_nums.with(|n| n.contains(&num)),
            )
          },
        ))
    })
}

fn distro_mark(cx: &Cx, ui: Ui) -> Stack {
  let t = Theme::get(cx);
  let hovered = cx.signal(false);
  let turn = cx.animate(move || if hovered.get() { -14.0 } else { 0.0 }, move || t.bouncy());
  let grow = cx.animate(move || if hovered.get() { 1.15 } else { 1.0 }, move || t.bouncy());
  Stack::new()
    .child(
      Row::new()
        .style(move || Style::new().rotate(turn.get()).scale(grow.get()))
        .child(glyph(cx, 0xF303, 21.0, move || t.pal.get().violet)),
    )
    // the hit area reaches 6 px past the glyph
    .child(hit_area().hovered(hovered).on_click(move |_| ui.toggle(Panel::Notifs)))
}

fn slot(
  cx: &Cx,
  t: Theme,
  num: u32,
  active: impl Fn() -> bool + 'static,
  occupied: impl Fn() -> bool + 'static,
) -> Button {
  let active = std::rc::Rc::new(active);
  let hovered = cx.signal(false);
  let a = active.clone();
  // a gentle spring (5 % overshoot); Bouncy felt like too much
  let width = cx.animate(move || if a() { 24.0 } else { 7.5 }, move || t.panel());
  let a = active.clone();
  let scale = cx.animate(move || if hovered.get() && !a() { 1.35 } else { 1.0 }, move || t.snap());
  let a = active.clone();
  Button::new(Row::new().style(move || {
    let p = t.pal.get();
    let (on, full) = (a(), occupied());
    let style = Style::new()
      .width(width.get())
      .height(7.5)
      .radius(3.75)
      .scale(scale.get())
      .transition(t.canim())
      .transition_for(Property::Transform, Transition::new(0));
    let clear = Color::rgba(0, 0, 0, 0);
    let fill = if on {
      p.blue
    } else if full {
      p.muted
    } else {
      clear
    };
    style
      .background(fill)
      .border(if on || full { 0.0 } else { 1.4 }, p.comment)
  }))
  .style(move || Style::new().width(width.get() + 6.0).height(22.0))
  .hovered(hovered)
  .on_click(move |cx| cx.hyprland().focus_workspace(&num.to_string()))
}
