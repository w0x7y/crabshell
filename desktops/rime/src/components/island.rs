//! One island of the bar: its own layer surface ("rime-island": blur masked to
//! the glass, swayfx shadows off; bar/mod.rs draws the shadow underneath).
//! The surface keeps a fixed size and only the glass animates inside it, because
//! resizing a layer surface every frame stutters: the surface grows at once when
//! the glass needs room and shrinks after a shrinking glass has finished.

use std::rc::Rc;
use std::time::Duration;

use crabshell::prelude::*;

use super::{screen_size, surface};
use crate::theme::{self, Theme};

/// The edge that stays put while the glass grows and shrinks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Grow {
  Left,
  Right,
  Center,
}

type Handler = Rc<dyn Fn(&Cx)>;

pub struct Island {
  grow: Grow,
  side: Option<Edge>,
  margin: Rc<dyn Fn() -> i32>,
  padding: f32,
  spacing: u32,
  lit: Rc<dyn Fn() -> bool>,
  shown: Rc<dyn Fn() -> bool>,
  on_click: Option<Handler>,
  on_scroll: Option<Rc<dyn Fn(&Cx, i32)>>,
}

impl Island {
  /// An island anchored to the top edge only, which the compositor centers.
  pub fn new(grow: Grow) -> Island {
    Island {
      grow,
      side: None,
      margin: Rc::new(|| 0),
      padding: 12.0,
      spacing: 10,
      lit: Rc::new(|| false),
      shown: Rc::new(|| true),
      on_click: None,
      on_scroll: None,
    }
  }
  /// Anchors it to `side` too, `margin` pixels in.
  pub fn side(mut self, side: Edge, margin: impl Fn() -> i32 + 'static) -> Island {
    self.side = Some(side);
    self.margin = Rc::new(margin);
    self
  }
  pub fn padding(mut self, padding: f32) -> Island {
    self.padding = padding;
    self
  }
  pub fn spacing(mut self, spacing: u32) -> Island {
    self.spacing = spacing;
    self
  }
  pub fn lit(mut self, lit: impl Fn() -> bool + 'static) -> Island {
    self.lit = Rc::new(lit);
    self
  }
  pub fn shown(mut self, shown: impl Fn() -> bool + 'static) -> Island {
    self.shown = Rc::new(shown);
    self
  }
  /// Makes the whole glass clickable, with any button.
  pub fn on_click(mut self, handler: impl Fn(&Cx) + 'static) -> Island {
    self.on_click = Some(Rc::new(handler));
    self
  }
  pub fn on_scroll(mut self, handler: impl Fn(&Cx, i32) + 'static) -> Island {
    self.on_scroll = Some(Rc::new(handler));
    self
  }

  /// Shows the island on `output`. `content` builds the row inside the glass,
  /// given whether the pointer is over the glass. Returns the glass's place on
  /// the output, for its shadow, and the glass's target width.
  pub fn build(
    self,
    cx: &Cx,
    output: &Output,
    content: impl Fn(&Cx, Signal<bool>) -> Row + 'static,
  ) -> (Memo<Option<Rect>>, Memo<f32>) {
    let t = Theme::get(cx);
    let Island {
      grow,
      side,
      margin,
      padding,
      spacing,
      lit,
      shown,
      on_click,
      on_scroll,
    } = self;
    let screen = screen_size(cx, output);
    let content_rect = cx.signal(Rect::new(0.0, 0.0, 0.0, 0.0));
    let hovered = cx.signal(false);
    let target = {
      let shown = Rc::clone(&shown);
      cx.memo(move || {
        if shown() {
          content_rect.get().width + padding * 2.0
        } else {
          0.0
        }
      })
    };

    // no animation until the surface has settled
    let settled = cx.signal(false);
    cx.after(Duration::from_millis(600), move || settled.set(true));
    let glass_w = cx.animation(
      move || target.get(),
      move || {
        if settled.get_untracked() {
          t.ease(320)
        } else {
          Transition::new(0)
        }
      },
    );
    let (running, glass_w) = (glass_w.running(), glass_w.value());
    let surface_w = cx.signal(target.get_untracked());
    // grow at once, shrink once the glass has
    cx.effect(move || {
      let target = target.get();
      if target >= surface_w.get_untracked() || (!running.get() && glass_w.get_untracked() <= target + 0.5) {
        surface_w.set(target);
      }
    });
    let opacity = {
      let shown = Rc::clone(&shown);
      cx.animate(move || if shown() { 1.0 } else { 0.0 }, move || t.ease(200))
    };

    // the surface's width, and where the glass sits in it
    let width = move || surface_w.get().ceil().max(1.0);
    let glass = move || glass_w.get().clamp(0.0, width());
    let glass_x = move || match grow {
      Grow::Left => 0.0,
      Grow::Right => width() - glass(),
      Grow::Center => ((width() - glass()) / 2.0).round(),
    };
    let visible = {
      let shown = Rc::clone(&shown);
      cx.memo(move || shown() || surface_w.get().max(glass_w.get()) > 1.0)
    };

    // where the glass is on screen, for the shadow
    let margin2 = Rc::clone(&margin);
    let rect = cx.memo(move || {
      let surface_x = match side {
        Some(Edge::Left) => margin2() as f32,
        Some(_) => screen.get().0 - margin2() as f32 - width(),
        None => ((screen.get().0 - width()) / 2.0).round(),
      };
      (visible.get() && glass() > 2.0).then(|| {
        Rect::new(
          surface_x + glass_x(),
          theme::GAP as f32,
          glass(),
          theme::ISLAND_HEIGHT as f32,
        )
      })
    });

    let content = Rc::new(content);
    let output = output.clone();
    cx.lazy_window(
      move || visible.get(),
      move |cx| {
        let output = &output;
        let margin = Rc::clone(&margin);
        let lit = Rc::clone(&lit);
        let clickable = on_click.is_some();
        let row = content(cx, hovered)
          .gap(spacing)
          .align(Align::Center)
          .geometry(content_rect)
          .style(move || {
            let w = content_rect.get().width;
            let x = match grow {
              Grow::Left => padding,
              Grow::Right => glass() - padding - w,
              Grow::Center => ((glass() - w) / 2.0).round(),
            };
            Style::new()
              .shrink(0.0)
              .height(theme::ISLAND_HEIGHT as f32)
              .translate(x, 0.0)
              .opacity(opacity.get())
          });
        let mut button = Button::new(
          Row::new()
            .align(Align::Center)
            .style(move || Style::new().width(glass()).height(theme::ISLAND_HEIGHT as f32))
            .child(row),
        )
        .style(move || {
          surface(t, clickable && hovered.get(), lit())
            .width(glass())
            .height(theme::ISLAND_HEIGHT as f32)
            .clip(true)
        })
        .hovered(hovered)
        .cursor(if clickable {
          CursorShape::Pointer
        } else {
          CursorShape::Default
        });
        if let Some(click) = on_click.clone() {
          let (right, middle) = (Rc::clone(&click), Rc::clone(&click));
          button = button
            .on_click(move |cx| click(cx))
            .on_right_click(move |cx| right(cx))
            .on_middle_click(move |cx| middle(cx));
        }
        if let Some(scroll) = on_scroll.clone() {
          button = button.on_scroll(move |cx, steps| scroll(cx, steps));
        }
        let anchors = match side {
          Some(side) => Edge::Top | side,
          None => Edge::Top.into(),
        };
        PanelWindow::new(output)
          .anchors(anchors)
          .margins(move || {
            let m = margin();
            match side {
              Some(Edge::Left) => Margins::new(theme::GAP, 0, 0, m),
              Some(_) => Margins::new(theme::GAP, m, 0, 0),
              None => Margins::new(theme::GAP, 0, 0, 0),
            }
          })
          .height(theme::ISLAND_HEIGHT)
          .width(move || width() as u32)
          .exclusive_zone(-1)
          .layer(Layer::Top)
          .namespace("rime-island")
          .mask_content(true)
          .child(
            Row::new()
              .justify(match grow {
                Grow::Left => Justify::Start,
                Grow::Right => Justify::End,
                Grow::Center => Justify::Center,
              })
              .child(button),
          )
      },
    );
    (rect, target)
  }
}
