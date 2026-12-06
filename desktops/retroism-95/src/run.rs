//! The Run dialog: a field that finds installed programs or evaluates math as you type,
//! and in its Clipboard form, what you copied lately, to copy again.

use crabshell::prelude::*;

use crate::theme::{self, BOLD, Bevel, UI};
use crate::{AT_ONCE, Ui, frame};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
  Apps,
  Clip,
}

const W: f32 = 380.0;
const ROWS: u32 = 8;

/// One line of the list: what it shows, and what Enter or a click does with it.
#[derive(Clone, PartialEq, Debug)]
enum Item {
  Calc(Calculation),
  App { id: String, name: String },
  Text { id: u64, text: String },
  Image { id: u64, path: std::path::PathBuf },
}

impl Item {
  fn key(&self) -> String {
    match self {
      Item::Calc(_) => "calc".into(),
      Item::App { id, .. } => format!("app:{id}"),
      Item::Text { id, .. } | Item::Image { id, .. } => format!("clip:{id}"),
    }
  }
}

/// What Apps mode lists for `query`: a calculation first when `query` evaluates as math,
/// followed by the matching programs.
fn app_items(query: &str, apps: impl IntoIterator<Item = (String, String)>) -> Vec<Item> {
  let mut out = Vec::new();
  if let Some(calc) = Calculation::parse(query) {
    out.push(Item::Calc(calc));
  }
  out.extend(apps.into_iter().map(|(id, name)| Item::App { id, name }));
  out
}

/// The clipboard entries a query keeps: texts holding it, ignoring case, and pictures
/// only while the query is empty.
fn clip_items(entries: &[ClipboardEntry], query: &str) -> Vec<Item> {
  let query = query.to_lowercase();
  entries
    .iter()
    .filter_map(|e| match &e.content {
      ClipboardContent::Text(text) if text.to_lowercase().contains(&query) => Some(Item::Text {
        id: e.id,
        text: text.clone(),
      }),
      ClipboardContent::Image(path) if query.is_empty() => Some(Item::Image {
        id: e.id,
        path: path.clone(),
      }),
      _ => None,
    })
    .collect()
}

pub fn setup(cx: &Cx, ui: Ui) {
  // Start keeping the history now, so the dialog has something to show.
  let _ = cx.clipboard().history();
  cx.popover(ui.run, AT_ONCE, move |cx, output| {
    dialog(cx, output, ui, Mode::Apps)
  });
  cx.popover(ui.clip, AT_ONCE, move |cx, output| {
    dialog(cx, output, ui, Mode::Clip)
  });
}

/// `shell launcher apps|clip`: opens that dialog, closes it if already open, or
/// closes the other dialog first before opening this one so the window never morphs.
pub fn toggle(cx: &Cx, ui: Ui, mode: Mode) {
  let (target, other) = match mode {
    Mode::Apps => (ui.run, ui.clip),
    Mode::Clip => (ui.clip, ui.run),
  };
  let seq = ui.run_seq.get_untracked().wrapping_add(1);
  ui.run_seq.set(seq);
  if target.get_untracked() {
    target.set(false);
  } else if other.get_untracked() {
    other.set(false);
    cx.after_hidden(other, move |_| {
      if ui.run_seq.get_untracked() == seq {
        target.set(true);
      }
    });
  } else {
    target.set(true);
  }
}

fn dialog(cx: &Cx, output: &Output, ui: Ui, mode: Mode) -> PanelWindow {
  let pal = move || ui.pal();
  let entries = cx.desktop_entries();
  let history = cx.clipboard().history();
  let query = cx.signal(String::new());
  let picked = cx.signal(0_usize);
  let signal = match mode {
    Mode::Apps => ui.run,
    Mode::Clip => ui.clip,
  };
  let items = cx.memo({
    let entries = entries.clone();
    move || match mode {
      Mode::Apps => {
        let q = query.get();
        app_items(&q, entries.search(&q).into_iter().map(|e| (e.id, e.name)))
      }
      Mode::Clip => history.with(|h| clip_items(h, &query.get())),
    }
  });
  // A new query starts at the top.
  cx.effect(move || {
    items.with(|_| ());
    picked.set(0);
  });
  let open = move |cx: &Cx, item: Item| {
    match item {
      Item::Calc(calc) => cx.clipboard().set_text(calc.text),
      Item::App { id, .. } => cx.desktop_entries().launch(&id),
      Item::Text { id, .. } | Item::Image { id, .. } => cx.clipboard().copy(id),
    }
    signal.set(false);
  };
  let accept = move |cx: &Cx| {
    if let Some(item) = items.with_untracked(|all| all.get(picked.get_untracked()).cloned()) {
      open(cx, item);
    }
  };
  let row_h = if mode == Mode::Apps { 24 } else { 36 };
  let list = ListView::new(
    move || items.get(),
    Item::key,
    move |cx, item| {
      let here = move || {
        items.with(|all| all.get(picked.get()).map(Item::key)) == Some(item.with(Item::key))
      };
      let content: Box<dyn Widget> = match item.get_untracked() {
        Item::Calc(_) => Box::new(
          Row::new()
            .gap(6)
            .align(Align::Center)
            .style(Style::new().grow(1.0).min_width(0.0))
            .child(
              Text::new("=").style(
                Style::new()
                  .font(BOLD)
                  .width(16.0)
                  .text_align(TextAlign::Center),
              ),
            )
            .child(
              Text::new(move || {
                item.with(|i| match i {
                  Item::Calc(c) => match &c.hex {
                    Some(hex) => format!("{} ({hex})", c.text),
                    None => c.text.clone(),
                  },
                  _ => String::new(),
                })
              })
              .style(Style::new().font(BOLD)),
            )
            .child(
              Text::new(move || {
                item.with(|i| match i {
                  Item::Calc(c) => format!("{} - copy", c.expression),
                  _ => String::new(),
                })
              })
              .ellipsis(true)
              .style(move || {
                let p = pal();
                let s = Style::new().grow(1.0).shrink(1.0).min_width(0.0);
                if here() {
                  s.color(p.select_text)
                } else {
                  s.color(p.muted)
                }
              }),
            ),
        ),
        Item::App { id, .. } => {
          let icon = cx
            .app_icon(&id, 16)
            .unwrap_or_else(|| IconSource::Name("application-x-executable".into()));
          Box::new(
            Row::new()
              .gap(6)
              .align(Align::Center)
              .child(Icon::new(icon).size(16))
              .child(Text::rich(move || {
                let name = item.with(|i| match i {
                  Item::App { name, .. } => name.clone(),
                  _ => String::new(),
                });
                DesktopEntries::highlighted(&query.get(), &name, Span::default().bold())
              })),
          )
        }
        Item::Text { text, .. } => Box::new(
          Text::new(text.split_whitespace().collect::<Vec<_>>().join(" "))
            .ellipsis(true)
            .style(Style::new().width(W - 40.0)),
        ),
        Item::Image { path, .. } => Box::new(
          Row::new()
            .gap(8)
            .align(Align::Center)
            .child(Image::new(path).width(48).height(32).fit(Fit::Contain))
            .child(Text::new("Picture")),
        ),
      };
      Button::new(
        Row::new()
          .align(Align::Center)
          .padding(0, 4)
          .style(move || {
            let s = Style::new().grow(1.0).height(row_h as f32);
            if here() {
              let p = pal();
              s.background(p.select).color(p.select_text)
            } else {
              s
            }
          })
          .child(content),
      )
      .cursor(CursorShape::Default)
      .on_click(move |cx| open(cx, item.get_untracked()))
    },
  )
  .row_height(row_h)
  .height(row_h * ROWS)
  .current(move || Some(picked.get()))
  .scroll_bar(move || Some(Style::new().width(8.0).background(pal().shadow)));
  let empty = Text::new(match mode {
    Mode::Apps => "No program by that name.",
    Mode::Clip => "Nothing copied yet.",
  })
  .style(move || Style::new().color(pal().muted).padding(6, 6))
  .visible(move || items.with(Vec::is_empty));
  let body = Column::new()
    .gap(10)
    .padding(12, 12)
    .style(Style::new().width(W))
    .child(
      Row::new()
        .gap(8)
        .align(Align::Center)
        .child(Text::new(match mode {
          Mode::Apps => "Open:",
          Mode::Clip => "Find:",
        }))
        .child(theme::field(
          pal,
          TextInput::new(query)
            .focus(true)
            .on_accept(move |cx, _| accept(cx)),
          W - 80.0,
        )),
    )
    .child(theme::bevel(
      pal,
      || Bevel::Sunken,
      move || pal().field,
      (0, 0),
      Stack::new()
        .style(Style::new().grow(1.0))
        .child(list)
        .child(empty),
    ))
    .child(
      Row::new()
        .gap(6)
        .justify(Justify::End)
        .child(
          theme::button(cx, pal, "OK", true)
            .enabled(move || items.with(|i| !i.is_empty()))
            .on_click(accept),
        )
        .child(theme::button(cx, pal, "Cancel", false).on_click(move |_| signal.set(false))),
    );
  let close =
    frame::caption_button(cx, ui, "btn-close", "Close").on_click(move |_| signal.set(false));
  let (icon_name, caption, namespace) = match mode {
    Mode::Apps => ("programs", "Run", "retroism-95-run"),
    Mode::Clip => ("clip", "Clipboard", "retroism-95-clip"),
  };
  let title = frame::title_bar(icon_name, caption, ui, Row::new().child(close));
  PanelWindow::new(output)
    .layer(Layer::Overlay)
    .fit_content(true)
    .namespace(namespace)
    .on_key(move |_, event| {
      let count = items.with_untracked(Vec::len);
      match event.key {
        Key::Down if picked.get_untracked() + 1 < count => picked.update(|n| *n += 1),
        Key::Up if picked.get_untracked() > 0 => picked.update(|n| *n -= 1),
        Key::Up | Key::Down => {}
        _ => return false,
      }
      true
    })
    .style(move || Style::new().font(UI).color(pal().text))
    .child(frame::panel(ui, title, body))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn clipboard_filter_ignores_case_and_hides_pictures_while_searching() {
    let text = |id, t: &str| ClipboardEntry {
      id,
      content: ClipboardContent::Text(t.into()),
    };
    let picture = ClipboardEntry {
      id: 3,
      content: ClipboardContent::Image("/tmp/x.png".into()),
    };
    let all = [text(1, "Hello World"), text(2, "cargo build"), picture];
    assert_eq!(clip_items(&all, "").len(), 3);
    let found = clip_items(&all, "WORLD");
    assert_eq!(
      found,
      [Item::Text {
        id: 1,
        text: "Hello World".into()
      }]
    );
  }

  #[test]
  fn math_query_prepends_calculation_and_app_names_stay_plain() {
    let apps = vec![("calc".into(), "Calculator".into())];
    let items = app_items("2*(3+4)", apps.clone());
    assert_eq!(items.len(), 2);
    assert!(matches!(&items[0], Item::Calc(c) if c.text == "14" && c.expression == "2*(3+4)"));
    assert!(matches!(&items[1], Item::App { id, .. } if id == "calc"));

    let hex_items = app_items("=0xff+1", Vec::new());
    assert!(matches!(
        &hex_items[..],
        [Item::Calc(c)] if c.text == "256" && c.hex.as_deref() == Some("0x100")
    ));

    assert!(app_items("firefox", Vec::new()).is_empty());
    assert!(app_items("2048", Vec::new()).is_empty());
  }
}
