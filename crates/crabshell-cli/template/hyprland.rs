use crabshell::prelude::*;

const BAR: Style = Style::new()
  .background(Color::rgb(0x1e, 0x1e, 0x2e))
  .color(Color::rgb(0xcd, 0xd6, 0xf4))
  .font(Font::new("Inter", 13.0));
const WS: Style = Style::new().padding(2, 8).radius(4.0);
const WS_FOCUSED: Style = WS.background(Color::rgb(0x45, 0x47, 0x5a));
const WS_URGENT: Style = WS.background(Color::rgb(0xf3, 0x8b, 0xa8));

fn main() {
  // A key that works anywhere is bound in the compositor's config to
  // `crabshell ipc <target> <function>`, which calls a `cx.ipc` handler,
  // or to `global, <app id>:<name>` for a `cx.global_shortcut`.
  crabshell::run(|cx| cx.per_output(bar));
}

fn bar(cx: &Cx, output: &Output) -> PanelWindow {
  let clock = cx.clock(Precision::Minute);
  let workspaces = cx.hyprland().workspaces();
  let sink = cx.audio().default_sink();
  let monitor = output.name();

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
            workspaces.with(|all| {
              all
                .iter()
                .filter(|w| w.monitor == monitor && !w.name.starts_with("special:"))
                .cloned()
                .collect::<Vec<_>>()
            })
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
                let target = match ws.id {
                  Some(id) if id > 0 => id.to_string(),
                  _ => format!("name:{}", ws.name),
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
