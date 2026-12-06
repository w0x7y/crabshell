//! One overlay window holds every panel: the left panel sliding in from the
//! left edge, the launcher in the middle, quick settings at the right and the
//! power menu under its button. Panels open on a long soft curve and leave quickly.

use crate::switcher;
use crate::theme::*;
use crate::{Panel, Shared, State, calendar, home, launcher, notes, quick, wallpaper};
use crabshell::prelude::*;

/// 0 closed, 1 open, eased; the panel stays mounted until it has left.
pub fn presence(cx: &Cx, s: State, p: Panel) -> (ReadSignal<f32>, Memo<bool>) {
  let a = cx.animation(
    move || if s.is(p) { 1.0 } else { 0.0 },
    move || if s.is(p) { OPEN } else { CLOSE },
  );
  let value = a.value();
  let running = a.running();
  let mounted = cx.memo(move || s.is(p) || running.get() || value.get() > 0.001);
  (value, mounted)
}

// -------------------------------------------------------------------- power

const ACTIONS: [(&str, &str); 5] = [
  ("LOCK", "system-lock-screen-symbolic"),
  ("SUSPEND", "weather-clear-night-symbolic"),
  ("LOG OUT", "system-log-out-symbolic"),
  ("RESTART", "system-reboot-symbolic"),
  ("POWER OFF", "system-shutdown-symbolic"),
];

fn act(cx: &Cx, s: State, index: usize) {
  let logind = cx.logind();
  match index {
    0 => s.locked.set(true),
    1 => logind.suspend(),
    2 => logind.terminate_session(),
    3 => logind.reboot(),
    _ => logind.power_off(),
  }
}

/// Five round buttons. Lock runs at once; for the others the first press
/// arms one (it turns red and asks), the second carries it out.
fn power(cx: &Cx, s: State) -> Row {
  let armed = cx.signal(None::<usize>);
  cx.effect(move || {
    if !s.is(Panel::Power) {
      armed.set(None);
    }
  });
  ACTIONS
    .iter()
    .enumerate()
    .fold(Row::new().gap(8), |row, (i, (label, glyph))| {
      let on = move || armed.get() == Some(i);
      row.child(
        Column::new()
          .align(Align::Center)
          .gap(8)
          .style(Style::new().width(70.0))
          .child(
            Button::new(Icon::new(*glyph).size(18).tint(INK))
              .accessible_name(*label)
              .style(move || {
                Style::new()
                  .width(52.0)
                  .height(52.0)
                  .radius(26.0)
                  .background(if on() { RED } else { RAISED })
                  .transition(FADE)
              })
              .hover_style(Style::new().background(LINE))
              .on_click(move |cx| {
                if i == 0 || armed.get_untracked() == Some(i) {
                  s.close();
                  act(cx, s, i);
                } else {
                  armed.set(Some(i));
                }
              }),
          )
          .child(
            Text::new(move || {
              if on() {
                "SURE?".to_owned()
              } else {
                (*label).to_owned()
              }
            })
            .style(Style::new().font(caps(9.0, 1.4)).color(MUTED)),
          ),
      )
    })
}

// ------------------------------------------------------------------- window

pub fn window(cx: &Cx, o: &Output, s: State, sh: Shared, sw: WindowSwitcher) -> PanelWindow {
  let open = move || s.panel.get() != Panel::None;
  let screen = crate::screen(cx, o);
  let (w_of, h_of) = (move || screen.get().0, move || screen.get().1);
  let (l, l_on) = presence(cx, s, Panel::Launcher);
  let (q, q_on) = presence(cx, s, Panel::Quick);
  let (h, h_on) = presence(cx, s, Panel::Home);
  let (p, p_on) = presence(cx, s, Panel::Power);
  let (c, c_on) = presence(cx, s, Panel::Calendar);
  let (wp, wp_on) = presence(cx, s, Panel::Walls);
  let (n, n_on) = presence(cx, s, Panel::Notifs);
  let picker = wallpaper::picker(cx, s);
  // Alt+Tab is quick: it appears in 120 ms, not on the panels' long curve.
  let sw_anim = cx.animation(
    move || if s.is(Panel::Switcher) { 1.0 } else { 0.0 },
    Transition::new(120),
  );
  let w = sw_anim.value();
  let w_running = sw_anim.running();
  let w_on = cx.memo(move || s.is(Panel::Switcher) || w_running.get() || w.get() > 0.001);

  // The launcher dims the whole screen, quick settings and the left panel
  // the desktop under the bar; the power menu and calendar leave it as it is.
  let scrim = Button::new(Row::new())
    .cursor(CursorShape::Default)
    .style(move || {
      let dim = (l.get() * 0.72)
        .max(w.get() * 0.6)
        .max(wp.get() * 0.45)
        .max(q.get() * 0.5)
        .max(n.get() * 0.5)
        .max(h.get() * 0.4);
      let top = if l.get() > 0.0 || w.get() > 0.0 || wp.get() > 0.0 {
        0.0
      } else {
        crate::bar::HEIGHT
      };
      Style::new()
        .left(0.0)
        .right(0.0)
        .top(top)
        .bottom(0.0)
        .background(BLACK.with_alpha(dim))
    })
    .visible(open)
    .on_any_press(move |_, _| s.close());

  let lists = launcher::lists(cx, s);
  let launcher = launcher::panel(cx, s, lists)
    .visible(move || l_on.get())
    .style(move || {
      let v = l.get();
      launcher::FRAME
        .left((w_of() - launcher::W) / 2.0)
        .opacity(v.min(1.0))
        .scale(0.94 + 0.06 * v)
        .translate(0.0, 18.0 * (1.0 - v))
    });
  let quick = quick::panel(cx, s, sh, q_on)
    .visible(move || q_on.get())
    .style(move || {
      let v = q.get();
      quick::FRAME
        .opacity(v.min(1.0))
        .translate(36.0 * (1.0 - v), 0.0)
    });
  let center = notes::panel(cx, s, screen)
    .visible(move || n_on.get())
    .style(move || {
      let v = n.get();
      notes::FRAME
        .opacity(v.min(1.0))
        .translate(36.0 * (1.0 - v), 0.0)
    });
  let home = home::panel(cx, s, sh)
    .visible(move || h_on.get())
    .style(move || {
      let v = h.get();
      home::FRAME
        .opacity((v * 1.4).min(1.0))
        .translate(-(home::W + 20.0) * (1.0 - v), 0.0)
    });
  let power = Stack::new()
    .visible(move || p_on.get())
    .style(move || {
      let v = p.get();
      Style::new()
        .right(10.0)
        .top(crate::bar::HEIGHT + 6.0)
        .padding(16, 14)
        .radius(30.0)
        .background(CARD)
        .border(1.0, RAISED)
        .opacity(v.min(1.0))
        .translate(0.0, -10.0 * (1.0 - v))
    })
    .child(power(cx, s));
  // Mounted only while open (or fading out) so live ScreencopyViews capture zero frames at rest.
  let switcher = Stack::new()
    .visible(move || w_on.get())
    .style(move || {
      let v = w.get();
      let width = switcher::width(sw);
      Style::new()
        .left((w_of() - width) / 2.0)
        .top((h_of() - switcher::HEIGHT) / 2.0)
        .width(width)
        .height(switcher::HEIGHT)
        .padding(switcher::PAD.0, switcher::PAD.1)
        .radius(28.0)
        .background(CARD)
        .border(1.0, RAISED)
        .opacity(v)
        .scale(0.96 + 0.04 * v)
    })
    .child_when(move || w_on.get(), move |cx| switcher::panel(cx, sw));
  // A carousel along the bottom, so the desktop above stays in view.
  let walls = wallpaper::panel(cx, s, picker)
    .visible(move || wp_on.get())
    .style(move || {
      let v = wp.get();
      Style::new()
        .left((w_of() - wallpaper::W) / 2.0)
        .top(h_of() - wallpaper::H - 40.0)
        .width(wallpaper::W)
        .height(wallpaper::H)
        .radius(32.0)
        .clip(true)
        .background(CARD)
        .border(1.0, RAISED)
        .opacity(v.min(1.0))
        .translate(0.0, 24.0 * (1.0 - v))
    });
  let calendar = calendar::panel(cx, s)
    .visible(move || c_on.get())
    .style(move || {
      let v = c.get();
      calendar::FRAME
        .left((w_of() - calendar::W) / 2.0)
        .opacity(v.min(1.0))
        .translate(0.0, -10.0 * (1.0 - v))
    });

  PanelWindow::new(o)
    .anchors(Edge::Top | Edge::Bottom | Edge::Left | Edge::Right)
    .layer(Layer::Overlay)
    .exclusive_zone(-1)
    .namespace("glyph-dots-panels")
    .keyboard_focus(move || {
      if open() {
        KeyboardFocus::Exclusive
      } else {
        KeyboardFocus::None
      }
    })
    // Below the bar while a side panel is open, so its buttons still
    // toggle; the launcher's scrim takes the whole screen.
    .mask(move || match s.panel.get() {
      Panel::None => Some(Region::empty()),
      Panel::Launcher | Panel::Switcher | Panel::Walls => None,
      _ => Some(Region::rect(
        0,
        crate::bar::HEIGHT as i32,
        w_of() as u32,
        (h_of() - crate::bar::HEIGHT) as u32,
      )),
    })
    .on_key(move |cx, event| {
      if event.key == Key::Escape {
        s.close();
        return true;
      }
      match s.panel.get_untracked() {
        Panel::Launcher => return launcher::key(cx, s, lists, event),
        Panel::Switcher => return sw.key(event),
        Panel::Walls => return wallpaper::key(s, picker, event),
        _ => {}
      }
      false
    })
    .style(ROOT)
    .child(
      Stack::new()
        .style(move || Style::new().width(w_of()).height(h_of()))
        .child(scrim)
        .child(launcher)
        .child(quick)
        .child(center)
        .child(home)
        .child(power)
        .child(calendar)
        .child(switcher)
        .child(walls),
    )
}
