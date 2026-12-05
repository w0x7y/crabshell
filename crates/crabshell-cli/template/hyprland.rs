use crabshell::prelude::*;

const BAR: Style = Style::new()
  .background(Color::rgb(0x1e, 0x1e, 0x2e))
  .color(Color::rgb(0xcd, 0xd6, 0xf4))
  .font(Font::new("Inter", 13.0));
const WS: Style = Style::new().padding(2, 8).radius(4.0);
const WS_FOCUSED: Style = WS.background(Color::rgb(0x45, 0x47, 0x5a));
const WS_URGENT: Style = WS.background(Color::rgb(0xf3, 0x8b, 0xa8));
const TILE: Style = WS.width(160.0);
const TILE_PICKED: Style = WS_FOCUSED.width(160.0);

fn main() {
  // A key that works anywhere is bound in the compositor's config to
  // `crabshell ipc <target> <function>`, which calls a `cx.ipc` handler,
  // or to `global, <app id>:<name>` for a `cx.global_shortcut`.
  // The window switcher wants these in ~/.config/hypr/hyprland.lua:
  //   hl.bind("ALT + Tab", hl.dsp.exec_cmd("crabshell ipc switcher next"))
  //   hl.bind("ALT + SHIFT + Tab", hl.dsp.exec_cmd("crabshell ipc switcher prev"))
  // or, before Hyprland 0.57, in ~/.config/hypr/hyprland.conf:
  //   bind = ALT, Tab, exec, crabshell ipc switcher next
  //   bind = ALT SHIFT, Tab, exec, crabshell ipc switcher prev
  // Hyprland animates every layer window opening and closing, on top of
  // the switcher's own animation, unless a layer rule turns that off for
  // the shell's windows, whose namespace is "crabshell" unless a window
  // sets another, in ~/.config/hypr/hyprland.lua:
  //   hl.layer_rule({ name = "crabshell", match = { namespace = "^crabshell" }, no_anim = true })
  // Blur needs no rule: `blur` on a window asks Hyprland for it.
  crabshell::run(|cx| {
    cx.per_output(bar);
    switcher(cx);
  });
}

/// Alt+Tab: the windows in focus order; letting go of Alt focuses the pick.
fn switcher(cx: &Cx) {
  let switcher = cx.window_switcher();
  cx.popover(switcher.open(), Reveal::pop(), move |_cx, output| {
    PanelWindow::new(output)
      .fit_content(true)
      .style(BAR)
      .on_key(move |_cx, key| switcher.key(key))
      .child(Row::new().gap(4).padding(8, 8).children_keyed(
        move || switcher.windows().get(),
        |w| w.id,
        move |_cx, w| {
          let id = w.get_untracked().id;
          Button::new(Text::new(move || w.get().title).ellipsis(true))
            .style(move || {
              if switcher.picked().get() == Some(id) {
                TILE_PICKED
              } else {
                TILE
              }
            })
            .on_click(move |_| {
              switcher.picked().set(Some(id));
              switcher.accept();
            })
        },
      ))
  });
}

fn bar(cx: &Cx, output: &Output) -> PanelWindow {
  let clock = cx.clock(Precision::Minute);
  let workspaces = cx.hyprland().workspaces_on(&output.name());
  let sink = cx.audio().default_sink();

  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(30)
    .exclusive_zone(30)
    .style(BAR)
    .child(
      Row::new()
        .gap(8)
        .padding(4, 8)
        .child(Row::new().gap(4).children_keyed(
          move || {
            let shown = |w: &&HyprlandWorkspace| !w.is_special();
            workspaces.with(|all| all.iter().filter(shown).cloned().collect::<Vec<_>>())
          },
          |w| w.name.clone(),
          |_cx, ws| {
            Button::new(Text::new(move || ws.get().name))
              .style(move || match ws.get() {
                w if w.focused => WS_FOCUSED,
                w if w.urgent => WS_URGENT,
                _ => WS,
              })
              .on_click(move |cx| {
                let ws = ws.get();
                let target = match ws.number() {
                  Some(number) => number.to_string(),
                  None => format!("name:{}", ws.name),
                };
                cx.hyprland().focus_workspace(&target);
              })
          },
        ))
        .child(Spacer::new())
        .child(Tray::new().icon_size(18))
        .child(
          Button::new(Text::new(move || match sink.get() {
            Some(s) if s.muted => "muted".to_string(),
            Some(s) => format!("vol {}%", s.volume_percent),
            None => "no audio".to_string(),
          }))
          .on_click(|cx| cx.audio().toggle_mute())
          .on_scroll(|cx, steps| cx.audio().change_volume(steps * 5)),
        )
        .child(Text::new(move || {
          clock.get().strftime("%a %d %b  %H:%M").to_string()
        })),
    )
}
