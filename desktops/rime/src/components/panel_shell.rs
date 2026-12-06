//! A dropdown panel (dashboard, control center, launcher, wallpaper picker).
//! It is its own layer surface ("rime-panel": blur masked to the glass). The
//! surface keeps its full size, plus room for the spring's 5 % overshoot, and
//! the glass unfolds inside it, because resizing a layer surface every frame
//! costs a compositor round trip per frame and stutters. The input region
//! follows the glass. The catcher draws the shadow. `ui.open == name` opens it.

use std::collections::BTreeMap;
use std::rc::Rc;

use crabshell::prelude::*;

use super::{screen_size, surface};
use crate::theme::{self, Theme};
use crate::ui::{Panel, Ui};

/// Where each panel's glass is on one output, and how far it is open, for
/// the catcher's shadows.
#[derive(Clone, Copy)]
pub struct Panels {
  pub glass: Signal<BTreeMap<Panel, (Rect, f32)>>,
}

impl Panels {
  pub fn new(cx: &Cx) -> Panels {
    Panels {
      glass: cx.signal(BTreeMap::new()),
    }
  }
  pub fn animating(self) -> bool {
    self
      .glass
      .with(|all| all.values().any(|(_, progress)| *progress > 0.002))
  }
}

/// What a panel's body can follow.
#[derive(Clone, Copy)]
pub struct Shell {
  pub shown: Memo<bool>,
  /// Counts the times it opened, for what replays on each open.
  pub opened: ReadSignal<u32>,
  /// While the glass unfolds or folds.
  pub moving: ReadSignal<bool>,
  /// While the panel's surface is up, through its fold-away.
  pub surface: ReadSignal<bool>,
}

pub struct PanelShell {
  pub name: Panel,
  pub width: u32,
  pub pad: u32,
  /// Anchored to this side too, with a margin; centered without one.
  pub side: Option<(Edge, i32)>,
  /// Unfolds from the bottom instead of the top.
  pub from_bottom: bool,
  /// Centers the panel vertically on the output instead of anchoring top/bottom.
  pub center_y: bool,
  pub grab_keyboard: bool,
  pub margin_top: i32,
  /// Optional minimum layer-surface height so expanding content inside the
  /// panel animates smoothly without sending Wayland surface resizes per frame.
  pub max_height: Option<Memo<f32>>,
  /// Keys the panel's own widgets didn't use; Escape closes it after this.
  pub on_key: Option<Rc<dyn Fn(&Cx, &KeyEvent) -> bool>>,
}

impl PanelShell {
  pub fn new(name: Panel, width: u32) -> PanelShell {
    PanelShell {
      name,
      width,
      pad: 14,
      side: None,
      from_bottom: false,
      center_y: false,
      grab_keyboard: false,
      margin_top: theme::BAR_ZONE + theme::GAP,
      max_height: None,
      on_key: None,
    }
  }

  pub fn build<W: Widget>(
    self,
    cx: &Cx,
    output: &Output,
    panels: Panels,
    body: impl Fn(&Cx, Shell) -> W + 'static,
  ) -> Shell {
    let (t, ui) = (Theme::get(cx), Ui::get(cx));
    let PanelShell {
      name,
      width,
      pad,
      side,
      from_bottom,
      center_y,
      grab_keyboard,
      margin_top,
      max_height,
      on_key,
    } = self;
    let pad = pad as f32;
    let shown = cx.memo(move || ui.open.get() == name);
    let opened = cx.signal(0_u32);
    cx.effect(move || {
      if shown.get() {
        opened.update(|n| *n += 1);
      }
    });
    let progress = cx.animation(
      move || if shown.get() { 1.0 } else { 0.0 },
      move || {
        if shown.get_untracked() {
          t.panel()
        } else {
          Transition::new(t.ms(140 + 40)).easing(Easing::InCubic)
        }
      },
    );
    let moving = progress.running();
    let progress = progress.value();
    let body_rect = cx.signal(Rect::new(0.0, 0.0, 0.0, 0.0));
    let full_h = move || body_rect.get().height + pad * 2.0;
    let glass_h = move || (full_h() * progress.get()).round().max(0.0);
    let surface_h = move || match max_height {
      // Integral cap so `from_bottom` masks stay aligned and drawer cross-switches
      // don't inflate past `cap` with an unnecessary 1.06 multiplier.
      Some(cap) => cap.get().ceil().max(glass_h().ceil()),
      None => (full_h() * 1.06).ceil(),
    };
    let glass_y = move || if from_bottom { surface_h() - glass_h() } else { 0.0 };

    // where the glass is on screen, for the shadow the catcher draws
    let screen = screen_size(cx, output);
    let screen_w = move || screen.get().0;
    let screen_h = move || screen.get().1;
    cx.effect(move || {
      let x = match side {
        Some((Edge::Left, m)) => m as f32,
        Some((_, m)) => screen_w() - m as f32 - width as f32,
        None => ((screen_w() - width as f32) / 2.0).round(),
      };
      let y = if center_y {
        ((screen_h() - surface_h()) / 2.0).round()
      } else if from_bottom {
        screen_h() - theme::GAP as f32 - surface_h()
      } else {
        margin_top as f32
      };
      let rect = Rect::new(x, y + glass_y(), width as f32, glass_h());
      let p = progress.get();
      panels.glass.update(|all| {
        all.insert(name, (rect, p));
      });
    });

    let on_screen = cx.signal(false);
    let shell = Shell {
      shown,
      opened: opened.read_only(),
      moving,
      surface: on_screen.read_only(),
    };
    let body = Rc::new(body);
    let output = output.clone();
    cx.lazy_window(
      move || shown.get() || progress.get() > 0.002,
      move |cx| {
        let output = &output;
        let rise = move || 1.0 - progress.get().min(1.0);
        let y = move || {
          if from_bottom {
            glass_h() - pad - body_rect.get().height + rise() * 14.0
          } else {
            pad - rise() * 14.0
          }
        };
        let on_key = on_key.clone();
        let content = Column::new()
          .geometry(body_rect)
          .style(move || {
            Style::new()
              .width(width as f32 - pad * 2.0)
              .shrink(0.0)
              .left(pad)
              .top(y())
              .opacity((progress.get() * 1.6).min(1.0))
          })
          .child(body(cx, shell));
        let mut anchors = if center_y {
          Anchors::default()
        } else {
          Anchors::from(if from_bottom { Edge::Bottom } else { Edge::Top })
        };
        if let Some((edge, _)) = side {
          anchors = anchors | edge;
        }
        PanelWindow::new(output)
          .anchors(anchors)
          .margins(move || {
            let (left, right) = match side {
              Some((Edge::Left, m)) => (m, 0),
              Some((_, m)) => (0, m),
              None => (0, 0),
            };
            if center_y {
              Margins::new(0, right, 0, left)
            } else {
              Margins::new(margin_top, right, theme::GAP, left)
            }
          })
          .width(width)
          .height(move || surface_h() as u32)
          .exclusive_zone(-1)
          .layer(Layer::Overlay)
          .namespace("rime-panel")
          .shown(on_screen)
          .keyboard_focus(move || match (shown.get(), grab_keyboard) {
            (false, _) => KeyboardFocus::None,
            (true, true) => KeyboardFocus::Exclusive,
            (true, false) => KeyboardFocus::OnDemand,
          })
          .mask_content(true)
          .on_key(move |cx, event| {
            if on_key.as_ref().is_some_and(|f| f(cx, event)) {
              return true;
            }
            if event.key == Key::Escape {
              ui.close();
              return true;
            }
            false
          })
          .child(
            Column::new()
              .justify(if from_bottom { Justify::End } else { Justify::Start })
              .child(
                Column::new()
                  .style(move || {
                    surface(t, true, false)
                      .radius(theme::PANEL_RADIUS)
                      .clip(true)
                      .width(width as f32)
                      .height(glass_h())
                  })
                  .child(content),
              ),
          )
      },
    );
    shell
  }
}
