use crabshell::prelude::*;

const BAR: Style = Style::new()
  .background(Color::rgb(0x1e, 0x1e, 0x2e))
  .color(Color::rgb(0xcd, 0xd6, 0xf4))
  .font(Font::new("Inter", 13.0));
const CHIP: Style = Style::new()
  .background(Color::rgb(0x45, 0x47, 0x5a))
  .padding(2, 8)
  .radius(4.0);

fn main() {
  // A key that works anywhere is bound in the compositor's config to
  // `crabshell ipc <target> <function>`, which calls a `cx.ipc` handler.
  crabshell::run(|cx| cx.per_output(bar));
}

fn bar(cx: &Cx, output: &Output) -> PanelWindow {
  let count = cx.signal(0_u32);
  let clock = cx.clock(Precision::Minute);
  let sink = cx.audio().default_sink();
  let output_name = output.name();

  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(30)
    .exclusive_zone(30)
    .style(BAR)
    .child(
      Row::new()
        .gap(8)
        .padding(4, 8)
        .child(
          Button::new(Text::new(move || format!("clicked {} times", count.get())))
            .style(CHIP)
            .on_click(move |_| count.update(|n| *n += 1)),
        )
        .child(Text::new(output_name))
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
