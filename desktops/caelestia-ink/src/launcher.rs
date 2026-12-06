//! The app launcher that rises from the bottom edge. A leading ">" lists
//! the shell's own commands; opened for the clipboard, it lists what was
//! copied.

use crate::shape::{self, BAR, BORDER};
use crate::theme::*;
use crate::{Motion, State, Tab};
use crabshell::prelude::*;

/// The launcher is drawn 1.3125 times (21/16) the base drawer size, every
/// dimension alike.
const SCALE: f32 = 1.3125;
/// `v` pixels scaled by 21/16, rounded half away from zero.
const fn px(v: u32) -> u32 {
  (v * 21 + 8) / 16
}
pub const WIDTH: f32 = px(520) as f32;
/// The drawer's corners and the fillets where it meets the edge.
pub const RADIUS: f32 = shape::RADIUS * SCALE;
const ROW: f32 = px(44) as f32;
/// Apps in view; the rest scroll.
const ROWS: usize = 4;
const FIELD: f32 = px(36) as f32;
const ICON: u32 = px(24);
/// The drawer's padding, top and sides.
const PAD: u32 = px(10);
/// Between the list and the field.
const GAP: u32 = px(8);
/// A row's padding at each side.
const ROW_PAD: u32 = px(10);
const ROW_GAP: u32 = px(12);
/// A row's content: the drawer less its padding and the row's.
const ROW_W: f32 = WIDTH - 2.0 * PAD as f32 - 2.0 * ROW_PAD as f32;
const ROW_RADIUS: f32 = 16.0 * SCALE;
/// The drawer's depth with `rows` results, border band included.
const fn depth(rows: f32) -> f32 {
  BORDER + (2 * PAD + GAP) as f32 + rows * ROW + FIELD
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
  Tab(Tab),
  Session,
  Notifications,
  /// Put this clipboard history entry back on the clipboard.
  Copy(u64),
  /// Copy the item's label text (e.g. a calculator result) to the clipboard.
  CopyText,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
  pub key: String,
  pub name: String,
  pub detail: String,
  pub icon: String,
  pub command: Option<Command>,
}

const COMMANDS: [(&str, &str, &str, Command); 5] = [
  (
    "Dashboard",
    "Weather, calendar and resources",
    "view-grid-symbolic",
    Command::Tab(Tab::Dashboard),
  ),
  (
    "Media",
    "The record on the turntable",
    "folder-music-symbolic",
    Command::Tab(Tab::Media),
  ),
  (
    "Performance",
    "Temperatures and memory",
    "power-profile-performance-symbolic",
    Command::Tab(Tab::Performance),
  ),
  (
    "Session",
    "Log out, suspend, restart or shut down",
    "system-shutdown-symbolic",
    Command::Session,
  ),
  (
    "Notifications",
    "History, do not disturb and clear all",
    "preferences-system-notifications-symbolic",
    Command::Notifications,
  ),
];

/// Ranks the commands: names that start with the query first, then any match.
pub fn rank(query: &str, haystack: &[&str]) -> Option<u8> {
  if query.is_empty() {
    return Some(2);
  }
  let q = query.to_lowercase();
  let first = haystack.first()?.to_lowercase();
  if first.starts_with(&q) {
    Some(0)
  } else if first.split_whitespace().any(|w| w.starts_with(&q)) {
    Some(1)
  } else if haystack.iter().any(|h| h.to_lowercase().contains(&q)) {
    Some(2)
  } else {
    None
  }
}

/// The clipboard history, newest first, whose text holds `query`, any
/// case; images show only while the query is empty.
fn clips(history: &[ClipboardEntry], query: &str) -> Vec<Item> {
  let q = query.to_lowercase();
  history
    .iter()
    .filter_map(|e| {
      let (name, detail, icon) = match &e.content {
        ClipboardContent::Text(t) if t.to_lowercase().contains(&q) => {
          let line = t.trim().lines().next().unwrap_or_default();
          let lines = t.trim().lines().count();
          let detail = match lines {
            0 | 1 => format!("{} characters", t.chars().count()),
            n => format!("{n} lines"),
          };
          (
            line.chars().take(200).collect(),
            detail,
            "edit-paste-symbolic".into(),
          )
        }
        ClipboardContent::Image(path) if q.is_empty() => {
          let kind = path.extension().map_or_else(String::new, |e| {
            e.to_string_lossy().to_uppercase().replace("JPG", "JPEG")
          });
          let detail = format!("{kind} image");
          ("Image".into(), detail, path.to_string_lossy().into())
        }
        _ => return None,
      };
      Some(Item {
        key: format!("clip:{}", e.id),
        name,
        detail,
        icon,
        command: Some(Command::Copy(e.id)),
      })
    })
    .collect()
}

/// Evaluates a math query into a top calculator result row.
fn calc_item(query: &str) -> Option<Item> {
  let calc = Calculation::parse(query)?;
  let detail = match calc.hex {
    Some(hex) => format!("{} · {} · Copy", calc.expression, hex),
    None => format!("{} · Copy", calc.expression),
  };
  Some(Item {
    key: "calc".into(),
    name: calc.text,
    detail,
    icon: "accessories-calculator-symbolic".into(),
    command: Some(Command::CopyText),
  })
}

pub fn results(cx: &Cx, s: State) -> Memo<Vec<Item>> {
  let entries = cx.desktop_entries();
  // Asked at start, so the history keeps what is copied from then on.
  let history = cx.clipboard().history();
  cx.memo(move || {
    let query = s.query.get();
    if s.clip.get() {
      return history.with(|h| clips(h, &query));
    }
    if let Some(rest) = query.strip_prefix('>') {
      let rest = rest.trim();
      return COMMANDS
        .iter()
        .filter(|(name, detail, ..)| rank(rest, &[name, detail]).is_some())
        .map(|(name, detail, icon, command)| Item {
          key: format!(">{name}"),
          name: (*name).into(),
          detail: (*detail).into(),
          icon: (*icon).into(),
          command: Some(*command),
        })
        .collect();
    }
    let mut items = Vec::new();
    if let Some(calc) = calc_item(&query) {
      items.push(calc);
    }
    items.extend(entries.search(&query).into_iter().take(40).map(|e| Item {
      key: e.id,
      detail: if e.comment.is_empty() {
        e.generic_name
      } else {
        e.comment
      },
      name: e.name,
      icon: e.icon,
      command: None,
    }));
    items
  })
}

/// Rows in view: every command, or up to `ROWS` apps or clips.
fn rows(apps: Memo<Vec<Item>>) -> f32 {
  apps.with(|items| {
    if items.first().is_some_and(|i| i.key.starts_with('>')) {
      items.len()
    } else {
      items.len().clamp(1, ROWS)
    }
  }) as f32
}

/// Depth of the drawer from the bottom of the screen.
pub fn height(cx: &Cx, apps: Memo<Vec<Item>>) -> ReadSignal<f32> {
  cx.animate(move || depth(rows(apps)), MORPH)
}

fn run(cx: &Cx, s: State, item: &Item) {
  match item.command {
    None => cx.desktop_entries().launch(&item.key),
    Some(Command::Tab(tab)) => {
      s.tab.set(tab);
      s.close_all();
      s.dashboard.set(true);
      s.query.set(String::new());
      return;
    }
    Some(Command::Session) => {
      s.close_all();
      s.session.set(true);
      s.query.set(String::new());
      return;
    }
    Some(Command::Copy(id)) => cx.clipboard().copy(id),
    Some(Command::CopyText) => cx.clipboard().set_text(&item.name),
    Some(Command::Notifications) => {
      s.close_all();
      s.notifications.set(true);
      s.query.set(String::new());
      return;
    }
  }
  s.launcher.set(false);
  s.query.set(String::new());
}

pub fn key(cx: &Cx, s: State, apps: Memo<Vec<Item>>, event: &KeyEvent) -> bool {
  let count = apps.with(Vec::len);
  match event.key {
    Key::Down | Key::Tab if count > 0 => s.picked.update(|n| *n = (*n + 1) % count),
    Key::Up if count > 0 => s.picked.update(|n| *n = (*n + count - 1) % count),
    Key::Enter => {
      if let Some(item) = apps.with(|a| a.get(s.picked.get_untracked()).cloned()) {
        run(cx, s, &item);
      }
    }
    _ => return false,
  }
  true
}

fn row(s: State, item: Memo<Item>, index: impl Fn() -> usize + 'static) -> Button {
  let glyph = move || {
    item
      .with(|i| IconSource::parse(&i.icon))
      .unwrap_or_else(|| named("application-x-executable"))
  };
  let symbolic = move || item.with(|i| i.icon.ends_with("-symbolic"));
  // A copied image shows as a thumbnail.
  let picture = move || item.with(|i| i.icon.starts_with('/'));
  Button::new(
    Row::new()
      .align(Align::Center)
      .gap(ROW_GAP)
      .style(Style::new().width(ROW_W))
      .child(
        Icon::new(glyph)
          .fallback("application-x-executable")
          .size(ICON)
          .tint(move || symbolic().then_some(INK))
          .visible(move || !picture()),
      )
      .child(
        Image::from_source(move || item.with(|i| IconSource::parse(&i.icon)))
          .width(ICON)
          .height(ICON)
          .fit(Fit::Cover)
          .decode_size(Some((2 * ICON, 2 * ICON)))
          .style(Style::new().radius(ROW_RADIUS / 3.0).clip(true))
          .visible(picture),
      )
      .child(
        Column::new()
          .gap(px(1))
          .style(Style::new().grow(1.0).shrink(1.0))
          .child(
            Text::new(move || item.with(|i| i.name.clone()))
              .elide(Elide::End)
              .style(Style::new().font(sans(14.0 * SCALE)).color(INK)),
          )
          .child(
            Text::new(move || item.with(|i| i.detail.clone()))
              .elide(Elide::End)
              .style(
                Style::new()
                  .font(sans(12.0 * SCALE))
                  .color(MUTED)
                  .max_width(ROW_W - ICON as f32 - ROW_GAP as f32),
              ),
          ),
      ),
  )
  .style(
    Style::new()
      .height(ROW)
      .padding(0, ROW_PAD)
      .radius(ROW_RADIUS)
      .transition(FADE),
  )
  .hover_style(Style::new().background(CARD))
  .on_click(move |cx| {
    s.picked.set(index());
    run(cx, s, &item.get());
  })
}

/// The box stays put and the contents slide inside it, so opening moves a
/// layer; the box changes size only when the result count does. The
/// contents sit on the screen edge at their new size, so the search field
/// stays still while the box grows or shrinks over the list's top.
pub fn drawer(
  cx: &Cx,
  s: State,
  m: Motion,
  apps: Memo<Vec<Item>>,
  hovered: Signal<bool>,
) -> Button {
  // A new search starts at the top, and a closed launcher forgets it.
  cx.effect(move || {
    s.query.get();
    s.picked.set(0);
  });
  cx.effect(move || {
    if !s.launcher.get() {
      untrack(|| {
        s.query.set(String::new());
        s.clip.set(false);
      });
    }
  });
  let alive = cx.memo(move || s.launcher.get() || m.launcher.get() > 0.001);
  let list = ListView::new(
    move || apps.get(),
    |item: &Item| item.key.clone(),
    move |_cx, item| {
      let key = item.with_untracked(|i| i.key.clone());
      row(s, item, move || {
        apps.with(|a| a.iter().position(|i| i.key == key).unwrap_or(0))
      })
    },
  )
  .row_height(ROW as u32)
  .height(move || (rows(apps) * ROW) as u32)
  .current(move || Some(s.picked.get()))
  .highlight(
    Style::new()
      .background(SELECTED)
      .radius(ROW_RADIUS)
      .transition(Transition::new(160)),
  );

  let empty = Row::new()
    .align(Align::Center)
    .justify(Justify::Center)
    .gap(px(10))
    .style(Style::new().height(ROW))
    .visible(move || apps.with(Vec::is_empty))
    .child(icon("system-search-symbolic", px(18), FAINT))
    .child(Text::new("No matches").style(CAPTION.font(sans(14.0 * SCALE))));

  let field = Row::new()
    .align(Align::Center)
    .gap(px(10))
    .padding(0, px(14))
    .style(
      Style::new()
        .height(FIELD)
        .radius(FIELD / 2.0)
        .background(CARD),
    )
    .child(icon("system-search-symbolic", px(16), MUTED))
    .child(
      TextInput::new(s.query)
        .placeholder(move || {
          if s.clip.get() {
            "Search the clipboard"
          } else {
            "Apps, math, or \">\" for commands"
          }
          .to_owned()
        })
        .focus(move || s.launcher.get())
        .on_accept(move |cx, _| {
          if let Some(item) = apps.with(|a| a.get(s.picked.get_untracked()).cloned()) {
            run(cx, s, &item);
          }
        })
        .style(Style::new().grow(1.0).font(sans(14.0 * SCALE)).color(INK)),
    )
    .child(
      Button::new(icon("edit-clear-symbolic", px(14), MUTED))
        .accessible_name("Clear search")
        .style(Style::new().padding(px(4), px(4)).radius(12.0 * SCALE))
        .hover_style(Style::new().background(HOVER))
        .visible(move || s.query.with(|q| !q.is_empty()))
        .on_click(move |_| s.query.set(String::new())),
    );

  Button::new(
    Column::new()
      .padding(PAD, PAD)
      .gap(GAP)
      .style(move || {
        let (lh, target) = (m.launcher_h.get(), depth(rows(apps)));
        // The button centers the column; half the size change keeps
        // its bottom, and so the field, where it was.
        Style::new()
          .width(WIDTH)
          .height(target - BORDER)
          .shrink(0.0)
          .translate(0.0, (1.0 - m.launcher.get()) * lh + (lh - target) / 2.0)
          .opacity((m.launcher.get() * 1.4 - 0.2).clamp(0.0, 1.0))
      })
      .child(list.visible(move || apps.with(|a| !a.is_empty())))
      .child(empty)
      .child(field),
  )
  .cursor(CursorShape::Default)
  .hovered(hovered)
  .style(move || {
    let (w, h) = m.size.get();
    let lh = m.launcher_h.get();
    Style::new()
      .left((w + BAR - BORDER - WIDTH) / 2.0)
      .top(h - lh)
      .width(WIDTH)
      .height(lh)
      .radii(RADIUS, RADIUS, 0.0, 0.0)
      .clip(true)
  })
  .visible(move || alive.get())
}

#[cfg(test)]
mod tests {
  use super::{Command, calc_item, clips, rank};
  use crabshell::prelude::*;

  #[test]
  fn calculator_parses_math_and_skips_app_names() {
    let basic = calc_item("2*(3+4)").expect("math expression evaluates");
    assert_eq!(basic.key, "calc");
    assert_eq!(basic.name, "14");
    assert_eq!(basic.detail, "2*(3+4) · Copy");
    assert_eq!(basic.command, Some(Command::CopyText));

    let hex = calc_item("=0xff+1").expect("hex math evaluates");
    assert_eq!(hex.name, "256");
    assert_eq!(hex.detail, "0xff+1 · 0x100 · Copy");

    assert!(calc_item("firefox").is_none());
    assert!(calc_item("2048").is_none());
  }

  #[test]
  fn prefix_beats_word_beats_substring() {
    assert_eq!(rank("fir", &["Firefox"]), Some(0));
    assert_eq!(rank("fox", &["Fire Fox"]), Some(1));
    assert_eq!(rank("refo", &["Firefox"]), Some(2));
    assert_eq!(rank("zzz", &["Firefox", "web"]), None);
    assert_eq!(rank("", &["Anything"]), Some(2));
  }

  #[test]
  fn clips_filter_text_by_any_case_and_show_images_unfiltered() {
    let history = [
      ClipboardEntry {
        id: 1,
        content: ClipboardContent::Text("Hello World\nsecond".into()),
      },
      ClipboardEntry {
        id: 2,
        content: ClipboardContent::Image("/run/clip/2.png".into()),
      },
    ];
    let all = clips(&history, "");
    assert_eq!(all.len(), 2);
    assert_eq!(
      (all[0].name.as_str(), all[0].detail.as_str()),
      ("Hello World", "2 lines")
    );
    assert_eq!(all[1].icon, "/run/clip/2.png");
    let found = clips(&history, "world");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].key, "clip:1");
    assert!(clips(&history, "nope").is_empty());
  }
}
