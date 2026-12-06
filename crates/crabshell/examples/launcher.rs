//! A launcher: a box in the middle of every monitor that takes the
//! keyboard, with a search field over the installed apps, best match
//! first with the letters it matched in bold, a calculator row for a
//! query such as `2*(3+4)`, and an about window. Type to search, Up and
//! Down to pick, Enter to launch, or to copy the calculator's result.
//!
//! ```sh
//! cargo run --release -p crabshell --example launcher
//! ```

use crabshell::prelude::*;

const BOX: Style = Style::new()
  .background(Color::rgb(0x1e, 0x1e, 0x2e))
  .color(Color::rgb(0xcd, 0xd6, 0xf4))
  .padding(12, 12)
  .radius(10.0);
const FIELD: Style = Style::new()
  .background(Color::rgb(0x31, 0x32, 0x44))
  .padding(6, 8)
  .radius(6.0);
const ROW: Style = Style::new().padding(4, 8).radius(4.0);
const PICKED: Style = ROW.background(Color::rgb(0x45, 0x47, 0x5a));

#[allow(dead_code, reason = "the tests build the launcher, not main")]
fn main() {
  crabshell::run(|cx| {
    let about = cx.signal(false);
    cx.floating(about_window(about));
    cx.per_output(move |cx, output| launcher(cx, output, about));
  });
}

/// The window `about` shows; closing it sets `about` back.
pub fn about_window(about: Signal<bool>) -> FloatingWindow {
  FloatingWindow::new()
    .title("about crabshell")
    .width(320)
    .height(120)
    .visible(move || about.get())
    .on_close(move |_| about.set(false))
    .style(BOX)
    .child(Text::new("crabshell, a rust replacement for quickshell"))
}

/// The launcher on `output`.
pub fn launcher(cx: &Cx, output: &Output, about: Signal<bool>) -> PanelWindow {
  let entries = cx.desktop_entries();
  let query = cx.signal(String::new());
  let picked = cx.signal(0_usize);
  let shown = cx.memo({
    let entries = entries.clone();
    move || entries.search(&query.get())
  });
  // A new query starts at the top of what it finds.
  cx.effect(move || {
    shown.get();
    picked.set(0);
  });
  let calculation = cx.memo(move || Calculation::parse(&query.get()));
  let calculating = move || calculation.with(Option::is_some);
  let accept = move |cx: &Cx| {
    if let Some(result) = calculation.get_untracked() {
      cx.clipboard().set_text(result.text);
    } else if let Some(id) = shown.with(|apps| Some(apps.get(picked.get_untracked())?.id.clone())) {
      entries.launch(&id);
    }
  };
  PanelWindow::new(output)
    .layer(Layer::Overlay)
    .keyboard_focus(KeyboardFocus::Exclusive)
    .width(420)
    .height(360)
    .exclusive_zone(-1)
    .style(BOX)
    .on_key(move |_, key| {
      let count = shown.with(Vec::len);
      match key.key {
        Key::Down if picked.get_untracked() + 1 < count => picked.update(|n| *n += 1),
        Key::Up if picked.get_untracked() > 0 => picked.update(|n| *n -= 1),
        Key::Up | Key::Down => {}
        _ => return false,
      }
      true
    })
    .child(
      Column::new()
        .gap(8)
        .child(
          Row::new()
            .gap(8)
            .child(
              TextInput::new(query)
                .placeholder("search")
                .focus(true)
                .on_accept(move |cx, _| accept(cx))
                .style(FIELD.width(330.0)),
            )
            .child(
              Button::new(Text::new("about"))
                .style(FIELD)
                .on_click(move |_| about.set(true)),
            ),
        )
        .child_when(calculating, move |_| {
          Text::new(move || {
            calculation.with(|result| {
              let result = result.as_ref().map(|result| result.text.as_str());
              format!("= {}", result.unwrap_or_default())
            })
          })
          .style(PICKED)
        })
        .child(
          ListView::new(
            move || shown.get(),
            |app| app.id.clone(),
            move |cx, app| {
              let cx = cx.clone();
              let icon = move || {
                let found = cx.app_icon(&app.get().id, 16);
                found.unwrap_or(IconSource::Name("application-x-executable".into()))
              };
              Row::new()
                .gap(8)
                .align(Align::Center)
                .style(move || {
                  let here = shown.with(|apps| {
                    apps.get(picked.get()).map(|picked| &picked.id) == Some(&app.get().id)
                  });
                  if here { PICKED } else { ROW }
                })
                .child(
                  Icon::new(icon)
                    .fallback("application-x-executable")
                    .size(16),
                )
                .child(Text::rich(move || {
                  DesktopEntries::highlighted(&query.get(), &app.get().name, Span::default().bold())
                }))
            },
          )
          .row_height(28)
          .height(move || if calculating() { 244 } else { 280 })
          .current(move || Some(picked.get())),
        ),
    )
}
