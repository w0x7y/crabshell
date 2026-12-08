//! Search and launch applications, evaluate math inline, or copy something
//! from the clipboard history again.

use crate::State;
use crate::theme::*;
use crabshell::prelude::*;

const ROWS: usize = 6;
const ROW_W: f32 = 600.0;
/// Shown before anything is typed, the first few that are installed.
const FAVORITES: &[&str] = &[
  "firefox",
  "org.mozilla.firefox",
  "zen",
  "chromium",
  "google-chrome",
  "com.mitchellh.ghostty",
  "kitty",
  "Alacritty",
  "org.wezfurlong.wezterm",
  "foot",
  "org.gnome.Nautilus",
  "org.kde.dolphin",
  "thunar",
  "code",
  "dev.zed.Zed",
  "spotify",
  "discord",
  "steam",
  "obsidian",
  "org.pulseaudio.pavucontrol",
  "pavucontrol",
];

/// The rows for both modes, each numbered for the keyboard pick.
#[derive(Clone, Copy)]
struct Results {
  calc: Memo<Option<Calculation>>,
  apps: Memo<Vec<(usize, DesktopEntry)>>,
  clips: Memo<Vec<(usize, ClipboardEntry)>>,
}

impl Results {
  fn count(self, s: State) -> usize {
    if s.clip.get() {
      self.clips.with(Vec::len)
    } else {
      usize::from(self.calc.with(Option::is_some)) + self.apps.with(Vec::len)
    }
  }
}

fn results(cx: &Cx, s: State) -> Results {
  let history = cx.clipboard().history();
  let clips = cx.memo(move || {
    let query = s.query.get().trim().to_lowercase();
    history.with(|all| {
      all
        .iter()
        .filter(|e| clip_matches(e, &query))
        .take(ROWS)
        .cloned()
        .enumerate()
        .collect()
    })
  });
  let calc = cx.memo(move || {
    if s.clip.get() {
      None
    } else {
      Calculation::parse(&s.query.get())
    }
  });
  Results {
    calc,
    apps: apps(cx, s, calc),
    clips,
  }
}

/// A plain case-insensitive match; an image matches "image".
fn clip_matches(e: &ClipboardEntry, query: &str) -> bool {
  match &e.content {
    ClipboardContent::Text(t) => t.to_lowercase().contains(query),
    ClipboardContent::Image(_) => "image".contains(query),
    _ => false,
  }
}

fn calc_subtitle(calc: &Calculation) -> String {
  match &calc.hex {
    Some(hex) => format!("{} · {hex}", calc.expression),
    None => calc.expression.clone(),
  }
}

fn apps(cx: &Cx, s: State, calc: Memo<Option<Calculation>>) -> Memo<Vec<(usize, DesktopEntry)>> {
  let entries = cx.desktop_entries();
  let apps = entries.applications();
  let found = cx.memo(move || {
    let query = s.query.get();
    let offset = usize::from(calc.with(Option::is_some));
    let limit = ROWS.saturating_sub(offset);
    let picked = if query.trim().is_empty() {
      apps.with(|all| suggestions(all))
    } else {
      entries.search(&query).into_iter().take(limit).collect()
    };
    picked
      .into_iter()
      .enumerate()
      .map(|(i, e)| (i + offset, e))
      .collect()
  });
  cx.effect(move || {
    found.with(|_| ());
    calc.with(|_| ());
    s.clip.get();
    s.picked.set(0);
  });
  found
}

/// The first few favorites installed, then other apps to fill the rows.
fn suggestions(all: &[DesktopEntry]) -> Vec<DesktopEntry> {
  let shown = all.iter().filter(|e| !e.no_display);
  let mut fav: Vec<&DesktopEntry> = FAVORITES
    .iter()
    .filter_map(|id| {
      shown
        .clone()
        .find(|e| e.id.trim_end_matches(".desktop") == *id)
    })
    .take(ROWS)
    .collect();
  let rest: Vec<&DesktopEntry> = shown
    .filter(|e| !fav.iter().any(|f| f.id == e.id))
    .take(ROWS - fav.len())
    .collect();
  fav.extend(rest);
  fav.into_iter().cloned().collect()
}

fn launch(cx: &Cx, s: State, entry: &DesktopEntry) {
  cx.desktop_entries().launch(&entry.id);
  s.close();
}

/// Copies a history entry back and closes.
fn copy(cx: &Cx, s: State, entry: &ClipboardEntry) {
  cx.clipboard().copy(entry.id);
  s.close();
}

/// Copies a calculator result to the clipboard and closes.
fn copy_calc(cx: &Cx, s: State, calc: &Calculation) {
  cx.clipboard().set_text(calc.text.clone());
  s.close();
}

pub fn key(_cx: &Cx, s: State, count: Signal<usize>, e: &KeyEvent) -> bool {
  let count = count.get_untracked();
  match e.key {
    Key::Down | Key::Tab if count > 0 => s.picked.update(|n| *n = (*n + 1) % count),
    Key::Up if count > 0 => s.picked.update(|n| *n = (*n + count - 1) % count),
    Key::Up | Key::Down | Key::Tab => {}
    _ => return false,
  }
  true
}

pub fn view(cx: &Cx, s: State, count: Signal<usize>) -> Column {
  let results = results(cx, s);
  cx.effect(move || count.set(results.count(s)));
  let parent = cx.clone();
  let field = Row::new()
    .gap(10)
    .padding(0, 16)
    .align(Align::Center)
    .style(Style::new().height(46.0).radius(12.0).background(FILL))
    .child(
      line_symbol("magnifying-glass-bold", 17.0).style(
        Style::new()
          .font(Font::new(SYMBOLS_LINE, 17.0))
          .color(TEXT2),
      ),
    )
    .child(
      TextInput::new(s.query)
        .placeholder(move || {
          if s.clip.get() {
            "Search the clipboard"
          } else {
            "Search apps or calculate"
          }
          .to_string()
        })
        .focus(move || s.showing(crate::View::Launcher))
        .on_accept(move |_cx, _| {
          let picked = s.picked.get_untracked();
          if s.clip.get_untracked() {
            if let Some((_, e)) = results.clips.with_untracked(|r| r.get(picked).cloned()) {
              copy(&parent, s, &e);
            }
          } else if picked == 0
            && let Some(calc) = results.calc.get_untracked()
          {
            copy_calc(&parent, s, &calc);
          } else if let Some((_, e)) = results
            .apps
            .with_untracked(|r| r.iter().find(|(i, _)| *i == picked).cloned())
          {
            launch(&parent, s, &e);
          }
        })
        .style(Style::new().grow(1.0).font(text(16.0, 500)).color(TEXT)),
    )
    .child(
      Button::new(symbol("clipboard-text-fill", 16.0))
        .accessible_name("Clipboard history")
        .style(move || {
          Style::new()
            .width(32.0)
            .height(32.0)
            .radius(9.0)
            .color(if s.clip.get() { TEXT } else { TEXT3 })
            .background(if s.clip.get() {
              FILL2
            } else {
              Color::rgba(0, 0, 0, 0)
            })
            .transition(Transition::new(160))
        })
        .hover_style(Style::new().color(TEXT))
        .on_click(move |_| s.clip.update(|c| *c = !*c)),
    );

  let calc_on = move || s.picked.get() == 0;
  let calc_row = Button::new(
    Row::new()
      .gap(12)
      .align(Align::Center)
      .style(Style::new().width(ROW_W - 24.0))
      .child(
        Row::new()
          .align(Align::Center)
          .justify(Justify::Center)
          .style(
            Style::new()
              .width(32.0)
              .height(32.0)
              .radius(8.0)
              .background(BLUE),
          )
          .child(symbol("calculator-fill", 17.0)),
      )
      .child(
        Column::new()
          .gap(2)
          .style(Style::new().grow(1.0).shrink(1.0).min_width(0.0))
          .child(
            Text::new(move || {
              results
                .calc
                .with(|c| c.as_ref().map(|c| c.text.clone()).unwrap_or_default())
            })
            .ellipsis(true)
            .style(Style::new().font(digits(15.0, 600))),
          )
          .child(
            Text::new(move || {
              results
                .calc
                .with(|c| c.as_ref().map(calc_subtitle).unwrap_or_default())
            })
            .ellipsis(true)
            .style(SECONDARY),
          ),
      )
      .child(Text::new("Copy").style(SECONDARY).visible(calc_on)),
  )
  .accessible_name("Copy calculation result")
  .style(move || {
    TILE
      .radius(10.0)
      .height(50.0)
      .padding(0, 12)
      .background(if calc_on() { FILL2 } else { FILL })
  })
  .hover_style(Style::new().background(FILL2))
  .visible(move || results.calc.with(Option::is_some))
  .on_click(move |cx| {
    if let Some(calc) = results.calc.get_untracked() {
      copy_calc(cx, s, &calc);
    }
  });

  // As tall as its matches: the page is measured, so the island springs to
  // the new height while typing.
  let list = Column::new()
    .gap(2)
    .visible(move || !s.clip.get())
    .child(calc_row)
    .children_keyed(
      move || results.apps.get(),
      |(_, e): &(usize, DesktopEntry)| e.id.clone(),
      move |cx, item| {
        let on = move || item.with(|(i, _)| *i) == s.picked.get();
        let icons = cx.clone();
        let icon = move || {
          let icon = item.with(|(_, e)| e.icon.clone());
          icons
            .app_icon(&icon, 32)
            .unwrap_or_else(|| IconSource::Name(String::new()))
        };
        Button::new(
          Row::new()
            .gap(12)
            .align(Align::Center)
            .style(Style::new().width(ROW_W - 24.0))
            .child(Icon::new(icon).size(32))
            .child(
              Column::new()
                .gap(2)
                .style(Style::new().grow(1.0).shrink(1.0).min_width(0.0))
                .child(
                  Text::new(move || item.with(|(_, e)| e.name.clone()))
                    .ellipsis(true)
                    .style(Style::new().font(text(14.0, 600))),
                )
                .child(
                  Text::new(move || {
                    item.with(|(_, e)| {
                      if e.comment.is_empty() {
                        e.generic_name.clone()
                      } else {
                        e.comment.clone()
                      }
                    })
                  })
                  .ellipsis(true)
                  .style(SECONDARY),
                ),
            )
            .child(Text::new("Open").style(SECONDARY).visible(on)),
        )
        .style(move || {
          TILE
            .radius(10.0)
            .height(50.0)
            .padding(0, 12)
            .background(if on() { FILL2 } else { Color::rgba(0, 0, 0, 0) })
        })
        .hover_style(Style::new().background(FILL))
        .on_click(move |cx| launch(cx, s, &item.get().1))
      },
    );

  Column::new()
    .gap(12)
    .child(field)
    .child(
      Text::new(move || {
        match (
          s.clip.get(),
          s.query.with(|q| q.trim().is_empty()),
          results.calc.with(Option::is_some),
          results.apps.with(Vec::is_empty),
        ) {
          (true, ..) => "Clipboard",
          (false, _, true, true) => "Calculator",
          (false, true, ..) => "Suggestions",
          (false, false, ..) => "Applications",
        }
        .to_string()
      })
      .style(CAPTION.color(TEXT3).padding(0, 4)),
    )
    .child(list)
    .child(clip_list(s, results))
    .child(
      Text::new(move || {
        if s.clip.get() && s.query.with(|q| q.trim().is_empty()) {
          "Nothing copied yet"
        } else {
          "No matches"
        }
        .to_string()
      })
      .style(SECONDARY.padding(8, 4))
      .visible(move || {
        if s.clip.get() {
          results.clips.with(Vec::is_empty)
        } else {
          results.calc.with(Option::is_none) && results.apps.with(Vec::is_empty)
        }
      }),
    )
}

/// The clipboard history's matches: a line of each text, or a thumbnail.
fn clip_list(s: State, results: Results) -> Column {
  Column::new()
    .gap(2)
    .visible(move || s.clip.get())
    .children_keyed(
      move || results.clips.get(),
      |(_, e): &(usize, ClipboardEntry)| e.id,
      move |_cx, item| {
        let on = move || item.with(|(i, _)| *i) == s.picked.get();
        let image = move || match item.with(|(_, e)| e.content.clone()) {
          ClipboardContent::Image(path) => Some(path),
          _ => None,
        };
        let line = move || {
          item.with(|(_, e)| match &e.content {
            // Only the start shows, so a long copy costs no layout.
            ClipboardContent::Text(t) => {
              t.split_whitespace().take(40).collect::<Vec<_>>().join(" ")
            }
            ClipboardContent::Image(_) => "Image".into(),
            _ => String::new(),
          })
        };
        Button::new(
          Row::new()
            .gap(12)
            .align(Align::Center)
            .style(Style::new().width(ROW_W - 24.0))
            .child(
              symbol("text-align-left-fill", 18.0)
                .style(
                  Style::new()
                    .font(Font::new(SYMBOLS, 18.0))
                    .color(TEXT2)
                    .width(32.0)
                    .text_align(TextAlign::Center),
                )
                .visible(move || image().is_none()),
            )
            .child(
              Image::new(move || image().unwrap_or_default())
                .width(56)
                .height(36)
                .fit(Fit::Cover)
                .style(Style::new().radius(6.0).clip(true))
                .visible(move || image().is_some()),
            )
            .child(
              Text::new(line).ellipsis(true).style(
                Style::new()
                  .font(text(14.0, 500))
                  .grow(1.0)
                  .shrink(1.0)
                  .min_width(0.0),
              ),
            )
            .child(Text::new("Copy").style(SECONDARY).visible(on)),
        )
        .style(move || {
          TILE
            .radius(10.0)
            .height(50.0)
            .padding(0, 12)
            .background(if on() { FILL2 } else { Color::rgba(0, 0, 0, 0) })
        })
        .hover_style(Style::new().background(FILL))
        .on_click(move |cx| copy(cx, s, &item.get().1))
      },
    )
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn clipboard_filter_ignores_case_and_matches_images_by_name() {
    let text = ClipboardEntry {
      id: 1,
      content: ClipboardContent::Text("Cargo Clippy".into()),
    };
    let image = ClipboardEntry {
      id: 2,
      content: ClipboardContent::Image("/tmp/x.png".into()),
    };
    assert!(clip_matches(&text, "clip"));
    assert!(!clip_matches(&text, "fmt"));
    assert!(clip_matches(&image, ""));
    assert!(clip_matches(&image, "ima"));
    assert!(!clip_matches(&image, "clip"));
  }

  #[test]
  fn calculator_parses_math_and_skips_app_names() {
    let c = Calculation::parse("2 * (3 + 4)").unwrap();
    assert_eq!(c.text, "14");
    assert_eq!(calc_subtitle(&c), "2 * (3 + 4)");

    let hex = Calculation::parse("= 255").unwrap();
    assert_eq!(hex.text, "255");
    assert_eq!(calc_subtitle(&hex), "255 · 0xFF");

    assert!(Calculation::parse("firefox").is_none());
    assert!(Calculation::parse("2048").is_none());
  }
}
