//! [`WallPicker`], a row of slanted picture cards for choosing a
//! wallpaper.

use std::path::PathBuf;
use std::rc::Rc;

use crabshell_reactive::{Signal, untrack};

use crate::input::{ClickHandler, Handler, run_isolated};

type ApplyHandler = Rc<Handler<dyn Fn(&Cx, usize)>>;

use crate::{
  Animate, Canvas, Color, CursorShape, Cx, Easing, Edge, Fit, Image, IntoProp, Key, KeyboardFocus,
  Layer, Output, PanelWindow, Path, Point, Rect, Region, Stack, Stroke, Style, Transition,
};

/// Which keys drive a [`WallPicker`]. Any key in a list does that list's
/// action, whatever modifiers are held; an empty list turns it off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallPickerKeys {
  /// Move to the card on the left.
  pub previous: &'static [Key],
  /// Move to the card on the right.
  pub next: &'static [Key],
  /// Choose the focused card.
  pub apply: &'static [Key],
  /// Close without choosing.
  pub close: &'static [Key],
}

impl WallPickerKeys {
  /// The arrows move, Enter chooses and Escape closes.
  pub const DEFAULT: WallPickerKeys = WallPickerKeys {
    previous: &[Key::Left],
    next: &[Key::Right],
    apply: &[Key::Enter],
    close: &[Key::Escape],
  };
}

/// How a [`WallPicker`] looks, moves and takes input. Sizes are logical
/// pixels. Change what you need from [`DEFAULT`](Self::DEFAULT):
///
/// ```
/// use crabshell_ui::{Color, Key, WallPickerKeys, WallPickerStyle};
///
/// const PICKER: WallPickerStyle = WallPickerStyle {
///     slant: 60.0,
///     focused_border: Color::hex("#cba6f7"),
///     keys: WallPickerKeys {
///         previous: &[Key::Left, Key::Character('h')],
///         next: &[Key::Right, Key::Character('l')],
///         ..WallPickerKeys::DEFAULT
///     },
///     ..WallPickerStyle::DEFAULT
/// };
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallPickerStyle {
  /// A card's width a card or more away from the focus.
  pub card_width: f32,
  /// The focused card's width. A card between two places is between the
  /// two widths.
  pub focused_width: f32,
  /// Every card's height.
  pub card_height: f32,
  /// How far right a card's top edge sits from its bottom edge. 0 makes
  /// upright cards.
  pub slant: f32,
  /// The space between neighboring cards' edges. A pixel of overlap, the
  /// default, hides the backdrop between them.
  pub gap: f32,
  /// How far below the window's middle the cards' middle sits.
  pub offset_y: f32,
  /// The color over the whole output behind the cards.
  pub backdrop: Color,
  /// A card's color until its picture is decoded.
  pub placeholder: Color,
  /// Laid over a card a card or more away from the focus, and fading out
  /// as it comes into focus.
  pub dim: Color,
  /// The width of a card's outline, drawn inside its edges. 0 draws none.
  pub border_width: f32,
  /// The outline's color a card or more away from the focus.
  pub border: Color,
  /// The focused card's outline color.
  pub focused_border: Color,
  /// How the row slides to a new focus.
  pub scroll: Transition,
  /// How the picker comes in: the backdrop and cards fade in as the cards
  /// spread out from the middle.
  pub open: Transition,
  /// How it goes out, the same way backward.
  pub close: Transition,
  /// How far toward the middle the cards start when it opens, and end
  /// when it closes: 0 keeps them in place, so it only fades, and 1
  /// gathers them all at the middle.
  pub bloom: f32,
  /// Whether moving past either end goes round to the other.
  pub wrap: bool,
  /// Whether the mouse wheel moves the focus: up for the left card.
  pub wheel: bool,
  /// Whether clicking a card chooses it.
  pub click: bool,
  /// The keys that move, choose and close.
  pub keys: WallPickerKeys,
}

impl WallPickerStyle {
  /// Catppuccin Mocha colors, 180 pixel cards opening to 600 by 500,
  /// slanted 80, a 400 ms slide that rushes out and settles, a 280 ms
  /// bloom in and a 180 ms one out, the arrows, Enter, Escape and clicks,
  /// no wheel and no wrapping.
  pub const DEFAULT: WallPickerStyle = WallPickerStyle {
    card_width: 180.0,
    focused_width: 600.0,
    card_height: 500.0,
    slant: 80.0,
    gap: -1.0,
    offset_y: 0.0,
    backdrop: Color::rgba(30, 30, 46, 217),
    placeholder: Color::rgb(24, 24, 37),
    dim: Color::rgba(0, 0, 0, 150),
    border_width: 2.0,
    border: Color::rgba(255, 255, 255, 60),
    focused_border: Color::rgb(255, 255, 255),
    scroll: Transition::new(400).easing(Easing::OutExpo),
    open: Transition::new(280).easing(Easing::OutCubic),
    close: Transition::new(180).easing(Easing::InCubic),
    bloom: 0.3,
    wrap: false,
    wheel: false,
    click: true,
    keys: WallPickerKeys::DEFAULT,
  };

  /// Where card `index` sits with the focus at `focus`, a fractional card
  /// index while it slides: its left edge from the row's middle, its
  /// width, and how focused it is, 1 at the focus and 0 a card or more
  /// away.
  pub(crate) fn place(&self, index: usize, focus: f32) -> (f32, f32, f32) {
    let grow = self.focused_width - self.card_width;
    let near = |card: f32| (1.0 - (card - focus).abs()).max(0.0);
    let step = self.card_width - self.slant + self.gap;
    // At most the two cards around the focus are wider than the rest.
    let first = focus.floor();
    let left = |card: f32| {
      let wider = [first, first + 1.0]
        .into_iter()
        .filter(|&wide| wide >= 0.0 && wide < card)
        .map(|wide| grow * near(wide))
        .sum::<f32>();
      card * step + wider
    };
    let middle = |card: f32| left(card) + (self.card_width + grow * near(card)) / 2.0;
    let at = (middle(first + 1.0) - middle(first)).mul_add(focus - first, middle(first));
    let card = index as f32;
    (
      left(card) - at,
      self.card_width + grow * near(card),
      near(card),
    )
  }
}

/// A full-output overlay with a row of slanted cards, one per picture,
/// that widens the focused card and slides it to the middle. It only
/// shows and reports the choice: the config sets the wallpaper. Each
/// card reads its picture from the file's freedesktop thumbnail for its
/// box, as [`Image::thumbnail`](crate::Image::thumbnail) does, so a
/// folder of 8K wallpapers opens from a few kilobytes a card once file
/// managers or an earlier open have made them.
///
/// ```no_run
/// use std::path::PathBuf;
///
/// use crabshell_ui::{Cx, Output, PanelWindow, WallPicker, WallPickerStyle};
///
/// fn picker(cx: &Cx, output: &Output, walls: Vec<PathBuf>) -> PanelWindow {
///     let chosen = walls.clone();
///     WallPicker::new(output, walls)
///         .style(WallPickerStyle::DEFAULT)
///         .on_apply(move |_, index| println!("set {}", chosen[index].display()))
///         .on_close(|_| println!("closed"))
///         .window(cx)
/// }
/// ```
///
/// To animate it out as well as in, keep its window while it is
/// [`shown`](Self::shown), and close it with [`open`](Self::open). Decide
/// that through a memo of `open || shown`, so closing, which leaves it
/// true, doesn't build the window again:
///
/// ```no_run
/// use crabshell_reactive::Signal;
/// use crabshell_ui::{Cx, Output, PanelWindow, WallPicker};
///
/// // Build this window while `cx.memo(move || open.get() || shown.get())`
/// // is true.
/// fn picker(cx: &Cx, output: &Output, open: Signal<bool>, shown: Signal<bool>) -> PanelWindow {
///     WallPicker::new(output, Vec::new())
///         .open(move || open.get())
///         .shown(shown)
///         .on_close(move |_| open.set(false))
///         .window(cx)
/// }
/// ```
pub struct WallPicker {
  output: Output,
  images: crate::Prop<Vec<PathBuf>>,
  style: Option<crate::Prop<WallPickerStyle>>,
  selected: Option<Signal<usize>>,
  on_apply: Option<ApplyHandler>,
  on_close: Option<ClickHandler>,
  open: Option<crate::Prop<bool>>,
  shown: Option<Signal<bool>>,
}

impl WallPicker {
  /// A picker on `output` showing `images`, the picture files in order.
  pub fn new(output: &Output, images: impl IntoProp<Vec<PathBuf>>) -> WallPicker {
    WallPicker {
      output: output.clone(),
      images: images.into_prop(),
      style: None,
      selected: None,
      on_apply: None,
      on_close: None,
      open: None,
      shown: None,
    }
  }

  /// Whether it is open, `true` by default. It animates in when made open
  /// and when this turns true, and out when this turns false; closing, it
  /// takes no keys and lets clicks through.
  pub fn open(mut self, open: impl IntoProp<bool>) -> WallPicker {
    self.open = Some(open.into_prop());
    self
  }

  /// Shares whether anything of it shows: the picker writes `true` when it
  /// is made and `false` once it has animated out, when its window can go.
  pub fn shown(mut self, shown: Signal<bool>) -> WallPicker {
    self.shown = Some(shown);
    self
  }

  /// Sets how it looks, moves and takes input. The default is
  /// [`WallPickerStyle::DEFAULT`].
  pub fn style(mut self, style: impl IntoProp<WallPickerStyle>) -> WallPicker {
    self.style = Some(style.into_prop());
    self
  }

  /// Shares the focused card's index: the picker writes it as the focus
  /// moves and slides to it when the config sets it. The picker opens on
  /// it without sliding. Past the last card counts as the last.
  pub fn selected(mut self, selected: Signal<usize>) -> WallPicker {
    self.selected = Some(selected);
    self
  }

  /// Runs `handler` with the index of the card chosen by an apply key or
  /// a click. A panic in it is logged as `PanelWindow[<output>].on_apply`
  /// and disables it; the picker keeps moving.
  pub fn on_apply(mut self, handler: impl Fn(&Cx, usize) + 'static) -> WallPicker {
    self.on_apply = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` when a close key is pressed. A panic in it is logged
  /// as `PanelWindow[<output>].on_close` and disables it.
  pub fn on_close(mut self, handler: impl Fn(&Cx) + 'static) -> WallPicker {
    self.on_close = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// The overlay window: anchored to every edge of the output in the
  /// overlay layer, holding the keyboard. Its namespace is
  /// `crabshell-wall-picker`; set another on the window it returns.
  pub fn window(self, cx: &Cx) -> PanelWindow {
    let path: Rc<str> = format!("PanelWindow[{}]", self.output.name()).into();
    let apply = {
      let (path, on_apply) = (path.clone(), self.on_apply.clone());
      move |cx: &Cx, index: usize| {
        if let Some(handler) = &on_apply {
          run_isolated(&path, "on_apply", handler.clone(), |f| f(cx, index));
        }
      }
    };
    // The user's closures run only in these memos, never in a handler: a
    // panic is logged with the window's path, and the last value stays.
    let images = {
      let images = self.images.shared();
      cx.memo(move || images()).named(format!("{path}.images"))
    };
    let style = {
      let style = self
        .style
        .unwrap_or_else(|| WallPickerStyle::DEFAULT.into_prop())
        .shared();
      cx.memo(move || style()).named(format!("{path}.style"))
    };
    let style = move || {
      style
        .try_with(|look| *look)
        .unwrap_or(WallPickerStyle::DEFAULT)
    };
    let count = move || images.try_with(Vec::len).unwrap_or(0);
    let size = cx.signal(Rect::default());
    let open = {
      let open = self.open.unwrap_or_else(|| true.into_prop()).shared();
      cx.memo(move || open()).named(format!("{path}.open"))
    };
    // A binding that panicked before its first value counts as closed, so
    // the picker never holds the keyboard for good.
    let open = move || open.try_with(|open| *open).unwrap_or(false);
    // Closed until the first layout, just before the first draw, so the
    // bloom starts from nothing and none of it is spent before it shows.
    let laid_out = move || size.with(|size| *size != Rect::default());
    let bloom = cx.animation(
      move || if laid_out() && open() { 1.0_f32 } else { 0.0 },
      move || {
        let look = style();
        if open() { look.open } else { look.close }
      },
    );
    if let Some(shown) = self.shown {
      if !shown.get_untracked() {
        shown.set(true);
      }
      cx.effect(move || {
        let gone = !open() && !bloom.running().get() && bloom.value().get() == 0.0;
        if gone && shown.get_untracked() {
          shown.set(false);
        }
      });
    }
    let bloom = bloom.value();
    let selected = self.selected.unwrap_or_else(|| cx.signal(0));
    let focus = cx.animate(
      move || selected.get().min(count().saturating_sub(1)) as f32,
      move || style().scroll,
    );
    let pointer = cx.signal(None::<Point>);

    // The card drawn under `at`, a point in the window: of those whose
    // shape holds it, the nearest the focus, which is drawn on top.
    let hit = move |at: Point| {
      let look = style();
      let focus = focus.get();
      let size = size.get();
      let top = (size.height - look.card_height) / 2.0 + look.offset_y;
      let y = at.y - top;
      if !(0.0..look.card_height).contains(&y) {
        return None;
      }
      // How far in the slant moves the left edge on this row.
      let lean = look.slant * (1.0 - y / look.card_height);
      (0..count())
        .filter(|&index| {
          let (left, width, _) = look.place(index, focus);
          let x = at.x - (size.width / 2.0 + left);
          x >= lean && x < width - look.slant + lean
        })
        .min_by(|a, b| {
          let distance = |index: usize| (index as f32 - focus).abs();
          distance(*a).total_cmp(&distance(*b))
        })
    };

    let move_by = move |by: isize| {
      let count = count() as isize;
      if count == 0 {
        return;
      }
      let from = (selected.get_untracked() as isize).min(count - 1);
      let to = if style().wrap {
        (from + by).rem_euclid(count)
      } else {
        (from + by).clamp(0, count - 1)
      };
      selected.set(to as usize);
    };

    let card = move |cx: &Cx, item: crabshell_reactive::Memo<(usize, PathBuf)>| {
      let index = item.with_untracked(|(index, _)| *index);
      let place = move || {
        let look = style();
        let (left, width, near) = look.place(index, focus.get());
        (look, left, width, near)
      };
      // Only the focused card, and the one sliding to or from focus, holds
      // a focused-width picture; resting side cards hold `card_width`
      // instead, so they don't keep full-width decodes in the picture cache.
      let wide = cx.memo(move || {
        let total = count();
        let sel = selected.get().min(total.saturating_sub(1));
        (total > 0 && index == sel) || (index as f32 - focus.get()).abs() < 1.0
      });
      let side = move || {
        let look = style();
        if wide.get() {
          look.focused_width.max(look.card_width).round()
        } else {
          look.card_width.round()
        }
      };
      let height = move || style().card_height.round() as u32;
      // A file manager's thumbnail of the card's box, a few kilobytes,
      // rather than a decode of every full-size wallpaper.
      let picture = Image::new(move || item.with(|(_, path)| path.clone()))
        .fit(Fit::Cover)
        .width(move || side() as u32)
        .height(height)
        .thumbnail(move || Some((side() as u32, height())))
        .style(move || {
          let (_, _, width, _) = place();
          Style::new().left((width - side()) / 2.0).top(0.0)
        });
      let overlay = Canvas::new(move |pen| {
        let (look, _, width, near) = place();
        let height = look.card_height;
        let dim = Color {
          a: (f32::from(look.dim.a) * (1.0 - near)).round() as u8,
          ..look.dim
        };
        if dim.a > 0 {
          pen.fill(&quad(width, height, look.slant, 0.0), dim);
        }
        if look.border_width > 0.0 {
          let edge = quad(width, height, look.slant, look.border_width / 2.0);
          let color = look.border.lerp(&look.focused_border, near);
          pen.stroke(&edge, &Stroke::new(look.border_width, color));
        }
      })
      .style(Style::new().left(0.0).top(0.0).right(0.0).bottom(0.0));
      Stack::new()
        .style(move || {
          let (look, left, width, _) = place();
          let size = size.get();
          let distance = (index as f32 - focus.get()).abs();
          // Opening, each card's middle moves out from the row's middle.
          let shown = bloom.get();
          let spread = 1.0 - look.bloom.clamp(0.0, 1.0) * (1.0 - shown);
          let style = Style::new()
            .left(size.width / 2.0 + (left + width / 2.0) * spread - width / 2.0)
            .top((size.height - look.card_height) / 2.0 + look.offset_y)
            .width(width)
            .height(look.card_height)
            .background(look.placeholder)
            // Nearer cards on top, where a negative gap overlaps them.
            .z(-(distance * 16.0).round() as i32);
          // Fully shown, no opacity, so no layer.
          if shown < 1.0 {
            style.opacity(shown)
          } else {
            style
          }
        })
        .mask_region(move || {
          let (look, _, width, _) = place();
          let (h, s) = (look.card_height, look.slant);
          Some(Region::quad([
            (s, 0.0),
            (width, 0.0),
            (width - s, h),
            (0.0, h),
          ]))
        })
        .child(picture)
        .child(overlay)
    };

    // Mount only the cards whose open place lands inside the window plus a
    // one-card buffer on each side, so large wallpaper folders don't lay
    // out or decode off-screen cards every frame.
    let visible = cx.memo(move || {
      let total = count();
      if total == 0 {
        return 0..0;
      }
      let width = size.get().width;
      if width <= 0.0 {
        let sel = selected.get().min(total - 1);
        return sel..sel + 1;
      }
      let look = style();
      let focus = focus.get();
      let margin = (look.card_width - look.slant + look.gap)
        .abs()
        .max(look.card_width)
        .max(1.0);
      let mut first = total;
      let mut last = 0;
      for index in 0..total {
        let (left, card_width, _) = look.place(index, focus);
        let x = width / 2.0 + left;
        if x + card_width > -margin && x < width + margin {
          first = first.min(index);
          last = index + 1;
        }
      }
      if first < last { first..last } else { 0..0 }
    });

    let cards = Stack::new()
      .geometry(size)
      .style(Style::new().left(0.0).top(0.0).right(0.0).bottom(0.0))
      .children_keyed(
        move || {
          let range = visible.get();
          images
            .try_with(|all| {
              let end = range.end.min(all.len());
              let start = range.start.min(end);
              all[start..end]
                .iter()
                .cloned()
                .enumerate()
                .map(|(offset, path)| (start + offset, path))
                .collect()
            })
            .unwrap_or_default()
        },
        |item| item.clone(),
        card,
      );

    let on_click = apply.clone();
    let stage = crate::Button::new(cards)
      .pointer_position(pointer)
      .cursor(move || {
        let over = pointer.get().and_then(hit).is_some();
        if over && style().click {
          CursorShape::Pointer
        } else {
          CursorShape::Default
        }
      })
      .on_click(move |cx| {
        if !style().click || !open() {
          return;
        }
        if let Some(index) = untrack(|| pointer.get().and_then(hit)) {
          selected.set(index);
          on_click(cx, index);
        }
      })
      .on_scroll(move |_, steps| {
        if style().wheel && steps != 0 {
          move_by(-steps.signum() as isize);
        }
      });

    let on_close = self.on_close;
    PanelWindow::new(&self.output)
      .anchors(Edge::Left | Edge::Right | Edge::Top | Edge::Bottom)
      .exclusive_zone(-1)
      .layer(Layer::Overlay)
      .namespace("crabshell-wall-picker")
      .keyboard_focus(move || {
        if open() {
          KeyboardFocus::Exclusive
        } else {
          KeyboardFocus::None
        }
      })
      // Closing, clicks go through to what is below.
      .mask(move || (!open()).then(Region::empty))
      .style(move || {
        let backdrop = style().backdrop;
        let alpha = (f32::from(backdrop.a) * bloom.get().clamp(0.0, 1.0)).round() as u8;
        Style::new().background(Color {
          a: alpha,
          ..backdrop
        })
      })
      .on_key(move |cx, event| {
        if !open() {
          return false;
        }
        let keys = style().keys;
        let pressed = |list: &[Key]| list.contains(&event.key);
        if pressed(keys.previous) {
          move_by(-1);
        } else if pressed(keys.next) {
          move_by(1);
        } else if pressed(keys.apply) {
          // Held down, it chooses once.
          let count = count();
          if count > 0 && !event.repeat {
            apply(cx, selected.get_untracked().min(count - 1));
          }
        } else if pressed(keys.close) {
          if let Some(handler) = &on_close
            && !event.repeat
          {
            run_isolated(&path, "on_close", handler.clone(), |f| f(cx));
          }
        } else {
          return false;
        }
        true
      })
      .child(stage)
  }
}

/// A `width` by `height` card's slanted outline, moved `inset` in from
/// each edge, square to the edge.
fn quad(width: f32, height: f32, slant: f32, inset: f32) -> Path {
  // Along a row, a slanted edge moves in by more than the inset itself.
  let side = inset * slant.hypot(height) / height;
  let lean = slant * inset / height;
  Path::new()
    .move_to(Point::new(slant - lean + side, inset))
    .line_to(Point::new(width - lean - side, inset))
    .line_to(Point::new(width - slant + lean - side, height - inset))
    .line_to(Point::new(lean + side, height - inset))
    .close()
}
