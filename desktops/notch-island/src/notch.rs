//! The island: a black shape flush with the top edge whose width, height and
//! corner radius follow one spring, with each state's content cross-fading
//! inside it. Content never follows the spring: each state is laid out once at
//! its final size, pinned to the same screen pixels, and the moving shape clips
//! it, so nothing inside reflows or slides while the island morphs. Heavy views
//! mount lazily on open and unmount once faded out, keeping startup fast and
//! idle wakeups at zero.

use crate::media::Live;
use crate::theme::*;
use crate::{
  Mode, Osd, State, View, alttab, calendar, controls, launcher, media, notifications, prompts,
  session, status, switcher,
};
use crabshell::prelude::*;

pub const REST_H: f32 = 32.0;
pub const HEADER_H: f32 = 44.0;
/// The concave fillets where the island meets the top edge.
pub const SHOULDER: f32 = 8.0;
pub const MAX_W: f32 = crate::OPEN_W;
pub const MAX_H: f32 = 448.0;
/// The resting island without glyphs.
pub const REST_W: f32 = 104.0;
/// Room between the island's edge and a glyph, and between a glyph and the time.
const REST_PAD: f32 = 12.0;
const REST_GAP: f32 = 10.0;
const GLYPH_GAP: f32 = 6.0;
const COVER: f32 = 20.0;
const MOON: f32 = 13.0;
const DOT: f32 = 7.0;
const OSD: (f32, f32) = (360.0, 44.0);
/// Bottom corner radii: a little under a pill at rest and in the OSD.
pub const REST_R: f32 = 13.0;
const OSD_R: f32 = 18.0;
const TOAST_R: f32 = 25.0;
const OPEN_R: f32 = 28.0;
/// Space under the header before a page, and around its other three sides.
const PAGE_TOP: u32 = 6;
const PAGE_PAD: u32 = 20;
const TOAST: (f32, f32) = (440.0, 78.0);
/// Room around the largest shape for its shadow.
const MARGIN: f32 = 56.0;
pub const WIN_W: f32 = MAX_W + 2.0 * (SHOULDER + MARGIN);
const WIN_H: f32 = MAX_H + MARGIN;
const TAB_W: f32 = 36.0;
const TAB_H: f32 = 28.0;
const TAB_GAP: f32 = 4.0;
const TAB_R: f32 = 11.0;

/// The island's animated outline.
#[derive(Clone, Copy)]
pub struct Shape {
  pub w: ReadSignal<f32>,
  pub h: ReadSignal<f32>,
  pub r: ReadSignal<f32>,
  pub mode: Memo<Mode>,
}

impl Shape {
  /// Half the island's width in whole pixels, so both edges land on pixels
  /// and the island stays centered on the window.
  pub fn half(self) -> f32 {
    (self.w.get() / 2.0).round()
  }

  pub fn width(self) -> f32 {
    2.0 * self.half()
  }

  /// The island's left edge in the window.
  pub fn left(self) -> f32 {
    WIN_W / 2.0 - self.half()
  }

  /// The left offset inside the island that keeps content `w` wide centered
  /// on the window, wherever the island's edge is.
  pub fn pin(self, w: f32) -> f32 {
    (WIN_W - w) / 2.0 - self.left()
  }

  /// How far the island has grown toward its open size, 0 to 1.
  fn openness(self) -> f32 {
    ((self.h.get() - REST_H) / 160.0).clamp(0.0, 1.0)
  }
}

/// The resting island's width: the time in the middle, and the same room on
/// both sides for the wider glyph group, in whole even pixels.
fn rest_width(time: f32, left: f32, right: f32) -> f32 {
  let side = left.max(right);
  if side == 0.0 {
    return REST_W;
  }
  let w = time + 2.0 * (side + REST_GAP + REST_PAD);
  (w / 2.0).ceil().max(REST_W / 2.0) * 2.0
}

/// Initial height estimate for a lazily built page before its first layout
/// pass writes the exact measured height.
fn default_page_height(v: View) -> f32 {
  match v {
    View::Launcher => 376.0,
    View::Media => 172.0,
    View::Controls => 318.0,
    View::Notifications => 220.0,
    View::Calendar => 370.0,
    View::Status => 256.0,
    View::Wallpaper => 152.0,
    View::Power => 116.0,
  }
}

/// Width, height and bottom radius for each state. `page_h` is the open
/// page's or the prompt's measured height, `windows` the switcher's window count.
fn target(mode: Mode, rest_w: f32, hovered: bool, page_h: f32, windows: usize) -> (f32, f32, f32) {
  match mode {
    Mode::Rest => {
      let grow = if hovered { 1.0 } else { 0.0 };
      (rest_w + 10.0 * grow, REST_H + 3.0 * grow, REST_R)
    }
    Mode::Osd => (OSD.0, OSD.1, OSD_R),
    Mode::Toast => (TOAST.0, TOAST.1, TOAST_R),
    Mode::Open(_) => (MAX_W, (HEADER_H + page_h).round(), OPEN_R),
    Mode::Switcher => (alttab::width(windows), alttab::HEIGHT, OPEN_R),
    Mode::Polkit | Mode::Pairing => (prompts::W, page_h.round(), OPEN_R),
  }
}

pub fn window(cx: &Cx, o: &Output, s: State) -> PanelWindow {
  let live = Live::new(cx);
  let mode = cx.memo(move || s.mode());
  // The resting time and the glyph groups beside it, measured.
  let parts = [(); 3].map(|_| cx.signal(Size::default()));
  let rest_w = cx.memo(move || {
    let [time, left, right] = parts.map(|p| p.get().width);
    rest_width(time, left, right)
  });
  // Each page's last measured height, populated lazily when it opens.
  let heights = View::ALL.map(|_| cx.signal(Size::default()));
  let [polkit_size, pairing_size] = [(); 2].map(|_| cx.signal(Size::default()));
  let goal = cx.memo(move || {
    let mode = mode.get();
    let page_h = match mode {
      Mode::Open(v) => {
        let h = heights[v.index()].get().height;
        if h > 0.0 { h } else { default_page_height(v) }
      }
      Mode::Polkit => {
        let h = polkit_size.get().height;
        if h > 0.0 { h } else { 250.0 }
      }
      Mode::Pairing => {
        let h = pairing_size.get().height;
        if h > 0.0 { h } else { 220.0 }
      }
      _ => 0.0,
    };
    let windows = if mode == Mode::Switcher {
      s.sw.windows().with(Vec::len)
    } else {
      0
    };
    target(mode, rest_w.get(), s.hovered.get(), page_h, windows)
  });
  let w = cx.spring(move || goal.get().0, spring());
  let h = cx.spring(move || goal.get().1, spring());
  let r = cx.spring(move || goal.get().2, spring());
  let sh = Shape {
    w: w.value(),
    h: h.value(),
    r: r.value(),
    mode,
  };
  let (w_moving, h_moving, r_moving) = (w.running(), h.running(), r.running());
  // True until the island has returned to rest and every morph spring stopped.
  let expanded =
    cx.memo(move || mode.get() != Mode::Rest || w_moving.get() || h_moving.get() || r_moving.get());
  let shoot_cx = cx.clone();
  let launcher_count = cx.signal(0_usize);

  cx.effect(move || {
    if !s.open.get() {
      s.armed.set(None);
      s.weather_editing.set(false);
      s.query.set(String::new());
    }
  });
  // One grab for a page and the switcher: a click elsewhere closes either.
  let grab = cx.signal(false);
  cx.effect(move || grab.set(s.open.get() || s.sw.open().get()));
  // Closing only what is open, as `set` wakes readers even when nothing
  // changed and this effect would wake the one above forever.
  cx.effect(move || {
    if !grab.get() && untrack(|| s.open.get() || s.sw.open().get()) {
      untrack(|| s.close());
    }
  });

  let osd_on = move || sh.mode.get() == Mode::Osd;
  let osd_a = fade(cx, osd_on);
  let toast_on = move || sh.mode.get() == Mode::Toast;
  let toast_a = fade(cx, toast_on);
  let open_on = move || matches!(sh.mode.get(), Mode::Open(_));
  let open_a = fade(cx, open_on);
  let win_on = move || sh.mode.get() == Mode::Switcher;
  let win_a = fade(cx, win_on);
  let polkit_shown = cx.memo(move || sh.mode.get() == Mode::Polkit);
  let polkit_a = fade(cx, move || polkit_shown.get());
  let pairing_shown = cx.memo(move || sh.mode.get() == Mode::Pairing);
  let pairing_a = fade(cx, move || pairing_shown.get());

  PanelWindow::new(o)
    .anchors(Edge::Top)
    .width(WIN_W as u32)
    .height(WIN_H as u32)
    .layer(Layer::Top)
    .exclusive_zone(REST_H as i32)
    .namespace("notch-island")
    .keyboard_focus(move || {
      if grab.get() || matches!(mode.get(), Mode::Polkit | Mode::Pairing) {
        KeyboardFocus::Exclusive
      } else {
        KeyboardFocus::None
      }
    })
    .focus_grab(grab)
    .mask_content(true)
    .on_key(move |cx, e| key(cx, s, launcher_count, e))
    .style(ROOT)
    .child(
      Stack::new()
        .style(Style::new().width(WIN_W).height(WIN_H))
        .child(shoulder(sh, false))
        .child(shoulder(sh, true))
        .child(
          Stack::new()
            .style(move || {
              let (h, r) = (sh.h.get(), sh.r.get());
              let lift = sh.openness();
              Style::new()
                .left(sh.left())
                .top(0.0)
                .width(sh.width())
                .height(h.round())
                .background(BLACK)
                .radii(0.0, 0.0, r, r)
                .clip(true)
                .shadow(Shadow::new(
                  0.0,
                  2.0 + 12.0 * lift,
                  6.0 + 30.0 * lift,
                  Color::rgba(0, 0, 0, (40.0 + 70.0 * lift) as u8),
                ))
            })
            .child(rest(cx, s, sh, live, rest_w, parts))
            .child_when(
              move || osd_on() || osd_a.get() > 0.003,
              move |cx| osd(cx, s, sh, osd_a),
            )
            .child_when(
              move || toast_on() || toast_a.get() > 0.003,
              move |cx| toast(cx, s, sh, toast_a),
            )
            .child_when(
              move || open_on() || open_a.get() > 0.003,
              move |cx| {
                open(
                  cx,
                  s,
                  sh,
                  live,
                  launcher_count,
                  heights,
                  shoot_cx.clone(),
                  expanded,
                  open_a,
                )
              },
            )
            .child_when(
              move || win_on() || win_a.get() > 0.003,
              move |cx| windows(cx, s, sh, win_a),
            )
            .child_when(
              move || polkit_shown.get() || polkit_a.get() > 0.003,
              move |cx| prompt(cx, sh, polkit_shown, polkit_a, polkit_size, prompts::polkit),
            )
            .child_when(
              move || pairing_shown.get() || pairing_a.get() > 0.003,
              move |cx| {
                prompt(
                  cx,
                  sh,
                  pairing_shown,
                  pairing_a,
                  pairing_size,
                  prompts::pairing,
                )
              },
            ),
        ),
    )
}

/// One concave fillet joining the island to the screen's top edge.
pub fn shoulder(sh: Shape, right: bool) -> Canvas {
  Canvas::new(move |pen| {
    let r = SHOULDER;
    let path = if right {
      Path::new()
        .move_to(Point::new(0.0, r))
        .line_to(Point::new(0.0, 0.0))
        .line_to(Point::new(r, 0.0))
        .arc(Point::new(r, r), r, 270.0, -90.0)
        .close()
    } else {
      Path::new()
        .move_to(Point::new(0.0, 0.0))
        .line_to(Point::new(r, 0.0))
        .line_to(Point::new(r, r))
        .arc(Point::new(0.0, r), r, 0.0, -90.0)
        .close()
    };
    pen.fill(&path, BLACK);
  })
  .style(move || {
    let x = if right {
      sh.left() + sh.width()
    } else {
      sh.left() - SHOULDER
    };
    Style::new()
      .left(x)
      .top(0.0)
      .width(SHOULDER)
      .height(SHOULDER)
  })
}

/// Fades a state's content in after the shape starts moving, and out at once.
fn fade(cx: &Cx, on: impl Fn() -> bool + Copy + 'static) -> ReadSignal<f32> {
  cx.animate(
    move || if on() { 1.0 } else { 0.0 },
    move || if on() { fade_in() } else { fade_out() },
  )
}

/// The resting island: the time, with live glyphs at its ends. It is laid out
/// at the resting width without the hover grow, so hovering moves nothing.
fn rest(
  cx: &Cx,
  s: State,
  sh: Shape,
  live: Live,
  rest_w: Memo<f32>,
  [time_size, left_size, right_size]: [Signal<Size>; 3],
) -> Button {
  let on = move || sh.mode.get() == Mode::Rest;
  let a = fade(cx, on);
  let clock = cx.clock(Precision::Minute);

  let time = Row::new()
    .align(Align::Center)
    .justify(Justify::Center)
    .child(
      Text::new(move || clock.get().strftime("%H:%M").to_string())
        .style(Style::new().font(digits(14.0, 600)))
        .measured(time_size),
    );
  let left = Row::new()
    .gap(GLYPH_GAP as u32)
    .align(Align::Center)
    .style(Style::new().left(REST_PAD).top(0.0).height(REST_H))
    .measured(left_size)
    .child(media::cover_dot(live, COVER))
    .child(
      symbol("moon-fill", MOON)
        .style(Style::new().font(Font::new(SYMBOLS, MOON)).color(INDIGO))
        .visible(move || s.dnd.get()),
    );
  let right = Row::new()
    .gap(GLYPH_GAP as u32)
    .align(Align::Center)
    .style(Style::new().right(REST_PAD).top(0.0).height(REST_H))
    .measured(right_size)
    .child(media::waveform(live, 4, 3.0, 14.0).visible(move || live.playing.get()))
    .child(dot(RED).visible(move || live.rec.get()))
    .child(dot(ORANGE).visible(move || live.mic.get()))
    .child(dot(BLUE).visible(move || s.unseen.get()));

  Button::new(
    Stack::new()
      .style(move || Style::new().width(rest_w.get()).height(REST_H))
      .child(time)
      .child(left)
      .child(right),
  )
  .cursor(CursorShape::Pointer)
  .hovered(s.hovered)
  .accessible_name("Open the island")
  .style(move || {
    Style::new()
      .left(sh.pin(rest_w.get()))
      .top(0.0)
      .width(rest_w.get())
      .height(REST_H)
      .opacity(a.get())
  })
  .visible(move || on() || a.get() > 0.003)
  .on_click(move |_| {
    let view = if live.playing.get_untracked() && s.view.get_untracked() != View::Launcher {
      View::Media
    } else {
      s.view.get_untracked()
    };
    s.show(view);
  })
  .on_right_click(move |_| s.show(View::Launcher))
  .on_scroll(|cx, steps| cx.audio().change_volume(steps * 5))
}

fn dot(color: Color) -> Row {
  Row::new().style(
    Style::new()
      .width(DOT)
      .height(DOT)
      .radius(DOT / 2.0)
      .background(color),
  )
}

/// The volume or brightness level, shown for a moment after it changes.
fn osd(cx: &Cx, s: State, sh: Shape, a: ReadSignal<f32>) -> Button {
  let sink = cx.audio().default_sink();
  let lights = cx.brightness().devices();
  let level = cx.memo(move || match s.osd.get() {
    Osd::Volume => sink.with(|s| {
      s.as_ref()
        .map_or((0.0, true), |s| (s.volume_percent as f32 / 100.0, s.muted))
    }),
    Osd::Brightness => lights.with(|all| {
      all.first().map_or((0.0, false), |b| {
        (b.brightness as f32 / b.max_brightness.max(1) as f32, false)
      })
    }),
  });
  let fill = cx.animate(move || level.get().0.min(1.0), Transition::new(160));
  let icon = move || {
    match (s.osd.get(), level.get()) {
      (Osd::Brightness, _) => "sun-fill",
      (_, (_, true)) => "speaker-x-fill",
      (_, (v, _)) if v < 0.01 => "speaker-none-fill",
      (_, (v, _)) if v < 0.5 => "speaker-low-fill",
      _ => "speaker-high-fill",
    }
    .to_string()
  };
  const BAR_W: f32 = 222.0;

  Button::new(
    Row::new()
      .gap(14)
      .padding(0, 20)
      .align(Align::Center)
      .style(Style::new().width(OSD.0).height(OSD.1))
      .child(Text::glyph(icon).style(Style::new().font(Font::new(SYMBOLS, 18.0)).width(20.0)))
      .child(
        Stack::new()
          .style(
            Style::new()
              .width(BAR_W)
              .height(6.0)
              .radius(3.0)
              .background(FILL2)
              .clip(true),
          )
          .child(Row::new().style(move || {
            Style::new()
              .left(0.0)
              .top(0.0)
              .height(6.0)
              .width(BAR_W * fill.get())
              .background(if level.get().1 { TEXT3 } else { TEXT })
          })),
      )
      .child(
        Text::new(move || format!("{:.0}", level.get().0 * 100.0)).style(
          Style::new()
            .font(digits(13.0, 600))
            .color(TEXT2)
            .width(30.0)
            .text_align(TextAlign::End),
        ),
      ),
  )
  .cursor(CursorShape::Pointer)
  .accessible_name("Open controls")
  .style(move || {
    Style::new()
      .left(sh.pin(OSD.0))
      .top(0.0)
      .width(OSD.0)
      .height(OSD.1)
      .opacity(a.get())
  })
  .on_click(move |_| s.show(View::Controls))
}

/// A new notification, for a few seconds.
fn toast(cx: &Cx, s: State, sh: Shape, a: ReadSignal<f32>) -> Button {
  let note = notifications::by_id(cx, move || s.toast.get());
  Button::new(notifications::toast_row(cx, note).style(Style::new().width(TOAST.0).height(TOAST.1)))
    .cursor(CursorShape::Pointer)
    .hovered(s.hovered)
    .accessible_name("Open notifications")
    .style(move || {
      Style::new()
        .left(sh.pin(TOAST.0))
        .top(0.0)
        .width(TOAST.0)
        .height(TOAST.1)
        .opacity(a.get())
    })
    .on_click(move |_| s.show(View::Notifications))
}

/// Alt+Tab's window switcher.
fn windows(cx: &Cx, s: State, sh: Shape, a: ReadSignal<f32>) -> Column {
  let n = move || s.sw.windows().with(Vec::len);
  alttab::view(cx, s.sw).style(move || {
    Style::new()
      .left(sh.pin(alttab::width(n())))
      .top(0.0)
      .width(alttab::width(n()))
      .height(alttab::HEIGHT)
      .opacity(a.get())
  })
}

/// A prompt that takes the island over, measured for the island to fit.
fn prompt(
  cx: &Cx,
  sh: Shape,
  shown: Memo<bool>,
  a: ReadSignal<f32>,
  size: Signal<Size>,
  build: fn(&Cx, Memo<bool>) -> Column,
) -> Column {
  build(cx, shown).measured(size).style(move || {
    Style::new()
      .left(sh.pin(prompts::W))
      .top(0.0)
      .width(prompts::W)
      .opacity(a.get())
  })
}

/// The open island: a header with the tabs, and the active page under it.
#[allow(clippy::too_many_arguments)]
fn open(
  cx: &Cx,
  s: State,
  sh: Shape,
  live: Live,
  launcher_count: Signal<usize>,
  heights: [Signal<Size>; 8],
  shoot_cx: Cx,
  expanded: Memo<bool>,
  a: ReadSignal<f32>,
) -> Column {
  let pages = View::ALL.into_iter().fold(
    Stack::new().style(Style::new().width(MAX_W).height(MAX_H - HEADER_H)),
    |stack, v| {
      let on = move || s.showing(v);
      let pa = fade(cx, on);
      let size = heights[v.index()];
      let shoot_cx = shoot_cx.clone();
      stack.child_when(
        move || on() || pa.get() > 0.003,
        move |cx| {
          let content = match v {
            View::Launcher => launcher::view(cx, s, launcher_count),
            View::Media => media::view(cx, s, live),
            View::Controls => controls::view(cx, s, shoot_cx.clone(), expanded),
            View::Notifications => notifications::view(cx, s),
            View::Calendar => calendar::view(cx, s),
            View::Status => status::view(cx, s),
            View::Wallpaper => switcher::view(s),
            View::Power => session::power(s),
          };
          page(v, size, pa, content)
        },
      )
    },
  );

  Column::new()
    .style(move || {
      Style::new()
        .left(sh.pin(MAX_W))
        .top(0.0)
        .width(MAX_W)
        .height(MAX_H)
        .opacity(a.get())
    })
    .child(header(cx, s))
    .child(pages)
}

/// One page under the header, padded alike on its left, right and bottom,
/// writing its size to `size` for the island to follow.
fn page(v: View, size: Signal<Size>, a: ReadSignal<f32>, content: Column) -> Row {
  // The wallpaper row runs to the island's edges and pads itself.
  let side = if v == View::Wallpaper { 0 } else { PAGE_PAD };
  Row::new()
    .style(move || {
      Style::new()
        .left(0.0)
        .top(0.0)
        .width(MAX_W)
        .padding_top(PAGE_TOP)
        .padding_bottom(PAGE_PAD)
        .padding_left(side)
        .padding_right(side)
        .opacity(a.get())
    })
    .measured(size)
    .child(content.style(Style::new().grow(1.0)))
}

fn header(cx: &Cx, s: State) -> Stack {
  let clock = cx.clock(Precision::Minute);
  let x = cx.animate(
    move || s.view.get().index() as f32 * (TAB_W + TAB_GAP),
    slide(),
  );
  let tabs_w = View::ALL.len() as f32 * (TAB_W + TAB_GAP) - TAB_GAP;
  let tabs = View::ALL
    .into_iter()
    .fold(Row::new().gap(TAB_GAP as u32), |row, v| {
      row.child(
        Button::new(symbol(v.glyph(), 16.0))
          .accessible_name(v.name())
          .style(move || {
            let on = s.view.get() == v;
            Style::new()
              .width(TAB_W)
              .height(TAB_H)
              .radius(TAB_R)
              .color(if on { TEXT } else { TEXT2 })
              .transition(Transition::new(160))
          })
          .hover_style(Style::new().color(TEXT).background(FILL))
          .on_click(move |_| s.show(v)),
      )
    });
  let tab_block = Stack::new()
    .style(
      Style::new()
        .left((MAX_W - tabs_w) / 2.0)
        .top((HEADER_H - TAB_H) / 2.0)
        .width(tabs_w)
        .height(TAB_H),
    )
    .child(Row::new().style(move || {
      Style::new()
        .left(0.0)
        .top(0.0)
        .width(TAB_W)
        .height(TAB_H)
        .radius(TAB_R)
        .background(FILL2)
        .translate(x.get(), 0.0)
    }))
    .child(tabs);

  Stack::new()
    .style(Style::new().width(MAX_W).height(HEADER_H))
    .child(
      Row::new()
        .padding(0, 22)
        .align(Align::Center)
        .child(
          Text::new(move || clock.get().strftime("%H:%M").to_string())
            .style(Style::new().font(digits(13.0, 600))),
        )
        .child(Spacer::new())
        .child(
          Text::new(move || clock.get().strftime("%a %-d %b").to_string())
            .style(SECONDARY.font(text(13.0, 500))),
        ),
    )
    .child(tab_block)
}

fn key(cx: &Cx, s: State, launcher_count: Signal<usize>, e: &KeyEvent) -> bool {
  match s.mode_untracked() {
    Mode::Switcher if e.key == Key::Character(' ') => {
      s.sw.accept();
      return true;
    }
    Mode::Switcher => return s.sw.key(e),
    Mode::Polkit if e.key == Key::Escape => {
      cx.polkit_agent().cancel();
      return true;
    }
    Mode::Pairing if e.key == Key::Escape => {
      cx.bluetooth_agent().reject();
      return true;
    }
    Mode::Open(_) => {}
    _ => return false,
  }
  let view = s.view.get_untracked();
  let typing =
    view == View::Launcher || (view == View::Calendar && s.weather_editing.get_untracked());
  match e.key {
    Key::Escape => {
      if view == View::Calendar && s.weather_editing.get_untracked() {
        s.weather_editing.set(false);
      } else if view == View::Launcher && !s.query.with_untracked(String::is_empty) {
        s.query.set(String::new());
      } else {
        s.close();
      }
      true
    }
    Key::Left | Key::Right if (!typing && view != View::Wallpaper) || e.modifiers.alt => {
      s.show(view.step(if e.key == Key::Left { -1 } else { 1 }));
      true
    }
    Key::Character(c @ '1'..='8') if !typing || e.modifiers.alt => {
      s.show(View::ALL[c as usize - '1' as usize]);
      true
    }
    _ if view == View::Launcher => launcher::key(cx, s, launcher_count, e),
    _ if view == View::Wallpaper => switcher::key(s, e),
    _ => false,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn shapes_fit_the_window() {
    for v in View::ALL {
      let (w, h, r) = target(Mode::Open(v), REST_W, false, default_page_height(v), 0);
      assert!(w + 2.0 * SHOULDER <= WIN_W && h <= WIN_H);
      assert_eq!(w, MAX_W, "every page is as wide, so the header never moves");
      assert!(r * 2.0 <= h);
    }
    let (w, h, _) = target(Mode::Polkit, REST_W, false, MAX_H, 0);
    assert!(w + 2.0 * SHOULDER <= WIN_W && h <= WIN_H);
    let (w, h, _) = target(Mode::Switcher, REST_W, false, 0.0, 30);
    assert!(w + 2.0 * SHOULDER <= WIN_W && h <= WIN_H);
    let (w, h, r) = target(Mode::Rest, REST_W, true, 0.0, 0);
    assert_eq!(w, REST_W + 10.0);
    assert!(r < h / 2.0, "a touch less round than a pill");
  }

  #[test]
  fn resting_width_fits_the_glyphs_and_keeps_the_time_centered() {
    assert_eq!(rest_width(40.0, 0.0, 0.0), REST_W);
    // A track playing: the cover on the left, the spectrum on the right.
    assert_eq!(rest_width(40.0, COVER, 18.0), 124.0);
    // Everything at once still leaves each side room for its group.
    let (time, left, right) = (39.5, 39.0, 45.0);
    let w = rest_width(time, left, right);
    assert_eq!(w % 2.0, 0.0, "even, so the time lands on a whole pixel");
    assert!((w - time) / 2.0 >= REST_PAD + right.max(left) + REST_GAP);
  }
}
