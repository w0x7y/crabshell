//! The Start menu: large entries, and cascades for program groups and power.

use crabshell::prelude::*;

use crate::session::Session;
use crate::theme::{self, Bevel, UI};
use crate::{Ui, Win, icons};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Main {
  Programs,
  Power,
}

/// Freedesktop main categories, in menu order, with the name the menu shows.
const GROUPS: [(&str, &str); 10] = [
  ("Utility", "Accessories"),
  ("Development", "Development"),
  ("Education", "Education"),
  ("Game", "Games"),
  ("Graphics", "Graphics"),
  ("Network", "Internet"),
  ("AudioVideo", "Multimedia"),
  ("Office", "Office"),
  ("Settings", "Preferences"),
  ("System", "System"),
];

const MAIN_ROW: u32 = 40;
const SUB_ROW: u32 = 26;
const SEP: u32 = 8;
const MAIN_W: f32 = 210.0;
const GROUP_W: f32 = 220.0;
const APP_W: f32 = 280.0;
/// The bevel and its one pixel of padding, on both sides of a menu.
const FRAME_W: f32 = 6.0;
/// The main column and both cascades side by side. The window keeps this width whatever
/// is open: Hyprland animates a layer's resize, which flashed black beside the menu as a
/// cascade opened or closed.
const MENU_W: u32 = (MAIN_W + GROUP_W + APP_W + 3.0 * FRAME_W) as u32;
const MAX_APPS: usize = 24;

#[derive(Clone, PartialEq, Debug)]
pub struct App {
  id: String,
  name: String,
  icon: String,
}

/// Puts each visible application in the first group its categories name. Apps that name
/// none of them go under "Other".
fn group(apps: &[DesktopEntry]) -> Vec<(String, Vec<App>)> {
  group_apps(
    apps
      .iter()
      .filter(|e| !e.no_display && !e.name.is_empty())
      .map(|e| {
        let app = App {
          id: e.id.clone(),
          name: e.name.clone(),
          icon: e.icon.clone(),
        };
        (app, e.categories.as_slice())
      }),
  )
}

fn group_apps<'a>(apps: impl Iterator<Item = (App, &'a [String])>) -> Vec<(String, Vec<App>)> {
  let mut out: Vec<(String, Vec<App>)> = GROUPS
    .iter()
    .map(|g| (g.1.to_string(), Vec::new()))
    .collect();
  out.push(("Other".into(), Vec::new()));
  for (app, categories) in apps {
    let slot = GROUPS
      .iter()
      .position(|(cat, _)| categories.iter().any(|c| c == cat))
      .unwrap_or(GROUPS.len());
    out[slot].1.push(app);
  }
  for (_, list) in &mut out {
    list.sort_by_key(|a| a.name.to_lowercase());
  }
  out.retain(|(_, list)| !list.is_empty());
  out
}

/// Starts the first application in a category, such as the terminal or the file manager.
pub fn launch_kind(cx: &Cx, category: &str) {
  let entries = cx.desktop_entries();
  let id = entries.applications().with_untracked(|all| {
    all
      .iter()
      .filter(|e| !e.no_display && e.categories.iter().any(|c| c == category))
      .map(|e| e.id.clone())
      .next()
  });
  match id {
    Some(id) => entries.launch(&id),
    None if category == "FileManager" => {
      let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
      cx.exec_detached(["xdg-open", home.as_str()]);
    }
    None => eprintln!("retroism-95: no application in category {category}"),
  }
}

/// A menu row that lights up under the pointer or while its cascade is open.
fn row(
  cx: &Cx,
  ui: Ui,
  lit: impl Fn() -> bool + Copy + 'static,
  hovered: Signal<bool>,
  height: u32,
  content: Row,
) -> Button {
  let _ = cx;
  Button::new(content.style(move || {
    let p = ui.pal();
    let on = lit() || hovered.get();
    Style::new()
      .height(height as f32)
      .grow(1.0)
      .padding(0, 6)
      .background(if on { p.select } else { p.face })
      .color(if on { p.select_text } else { p.text })
  }))
  .hovered(hovered)
  .cursor(CursorShape::Default)
}

/// The cascade mark: a solid 4 by 7 triangle in the row's text color.
fn arrow(ui: Ui, lit: impl Fn() -> bool + 'static) -> Canvas {
  Canvas::new(move |pen| {
    let p = ui.pal();
    let color = if lit() { p.select_text } else { p.text };
    for (x, h) in [(0.0, 7.0), (1.0, 5.0), (2.0, 3.0), (3.0, 1.0)] {
      pen.fill(&Path::rect(Rect::new(x, (7.0 - h) / 2.0, 1.0, h)), color);
    }
  })
  .style(Style::new().width(4.0).height(7.0).shrink(0.0))
}

fn main_item(
  cx: &Cx,
  ui: Ui,
  icon: &'static str,
  label: &'static str,
  cascade: Option<Main>,
  act: impl Fn(&Cx) + 'static,
) -> Button {
  let hovered = cx.signal(false);
  cx.effect(move || {
    if hovered.get() {
      ui.cascade.set(cascade);
    }
  });
  let mut content = Row::new()
    .gap(10)
    .align(Align::Center)
    .child(icons::icon(icon, 2))
    .child(Text::new(label))
    .child(Spacer::new());
  if cascade.is_some() {
    content = content.child(arrow(ui, move || {
      ui.cascade.get() == cascade || hovered.get()
    }));
  }
  row(
    cx,
    ui,
    move || cascade.is_some() && ui.cascade.get() == cascade,
    hovered,
    MAIN_ROW,
    content,
  )
  .on_click(move |cx| {
    if cascade.is_none() {
      ui.start.set(false);
    }
    act(cx);
  })
}

fn frame(ui: Ui, child: impl Widget) -> Row {
  theme::bevel(
    move || ui.pal(),
    || Bevel::Window,
    move || ui.pal().face,
    (1, 1),
    child,
  )
}

fn main_column(cx: &Cx, ui: Ui) -> Row {
  frame(
    ui,
    Column::new()
      .style(Style::new().width(MAIN_W))
      .child(main_item(
        cx,
        ui,
        "programs",
        "Programs",
        Some(Main::Programs),
        |_| {},
      ))
      .child(main_item(
        cx,
        ui,
        "computer",
        "Your Computer",
        None,
        move |_| ui.computer.set(Win::Open),
      ))
      .child(main_item(cx, ui, "folder", "Files", None, |cx| {
        launch_kind(cx, "FileManager")
      }))
      .child(main_item(cx, ui, "terminal", "Terminal", None, |cx| {
        launch_kind(cx, "TerminalEmulator")
      }))
      .child(main_item(cx, ui, "gear", "Settings", None, move |_| {
        ui.settings_tab.set(0);
        ui.settings.set(Win::Open)
      }))
      .child(main_item(
        cx,
        ui,
        "control",
        "Control Panel",
        None,
        move |_| ui.control.set(Win::Open),
      ))
      .child(main_item(cx, ui, "run", "Run...", None, move |cx| {
        crate::run::toggle(cx, ui, crate::run::Mode::Apps)
      }))
      .child(theme::hsep(move || ui.pal()))
      .child(main_item(
        cx,
        ui,
        "power",
        "Shut Down...",
        Some(Main::Power),
        |_| {},
      )),
  )
}

pub fn menu(cx: &Cx, output: &Output, ui: Ui) -> PanelWindow {
  let entries = cx.desktop_entries();
  let apps = entries.applications();
  let groups = cx.memo(move || apps.with(|all| group(all)));
  let open_group = ui.group;
  cx.effect(move || {
    if ui.cascade.get() != Some(Main::Programs) {
      open_group.set(None);
    }
  });

  // Cascades hang down from their row, their first item level with it. Programs is the
  // first row, so its column starts at the top.
  let app_count = move || {
    open_group
      .get()
      .and_then(|i| groups.with(|g| g.get(i).map(|g| g.1.len())))
      .unwrap_or(0)
      .min(MAX_APPS) as u32
  };
  let app_top = move || open_group.get().unwrap_or(0) as u32 * SUB_ROW;
  let power_top = 7 * MAIN_ROW + SEP;

  let group_column = Column::new()
    .style(Style::new().width(GROUP_W))
    .children_keyed(
      move || {
        groups.with(|g| {
          g.iter()
            .map(|(name, _)| name.clone())
            .enumerate()
            .collect::<Vec<_>>()
        })
      },
      |(i, name)| (*i, name.clone()),
      move |cx, item| {
        let (i, name) = item.get_untracked();
        let hovered = cx.signal(false);
        cx.effect(move || {
          if hovered.get() {
            open_group.set(Some(i));
          }
        });
        row(
          cx,
          ui,
          move || open_group.get() == Some(i),
          hovered,
          SUB_ROW,
          Row::new()
            .gap(6)
            .align(Align::Center)
            .child(icons::icon("folder", 1))
            .child(Text::new(name))
            .child(Spacer::new())
            .child(arrow(ui, move || {
              open_group.get() == Some(i) || hovered.get()
            })),
        )
      },
    );

  let app_column = Column::new()
    .style(Style::new().width(APP_W))
    .children_keyed(
      move || {
        open_group
          .get()
          .and_then(|i| groups.with(|g| g.get(i).map(|g| g.1.clone())))
          .unwrap_or_default()
          .into_iter()
          .take(MAX_APPS)
          .collect::<Vec<_>>()
      },
      |a: &App| a.id.clone(),
      move |cx, app| {
        let hovered = cx.signal(false);
        let a = app.get_untracked();
        let entries = cx.desktop_entries();
        let icon = cx
          .app_icon(&a.icon, 16)
          .unwrap_or_else(|| IconSource::Name("application-x-executable".into()));
        row(
          cx,
          ui,
          || false,
          hovered,
          SUB_ROW,
          Row::new()
            .gap(6)
            .align(Align::Center)
            .child(Icon::new(icon).size(16))
            .child(
              Text::new(a.name)
                .ellipsis(true)
                .style(Style::new().shrink(1.0).min_width(0.0)),
            ),
        )
        .on_click(move |_| {
          entries.launch(&a.id);
          ui.start.set(false);
        })
      },
    );

  let lock_hovered = cx.signal(false);
  let lock_item = row(
    cx,
    ui,
    || false,
    lock_hovered,
    SUB_ROW,
    Row::new().align(Align::Center).child(Text::new("Lock")),
  )
  .on_click(move |_| {
    ui.start.set(false);
    ui.locked.set(true);
  });
  let power_column = Session::ALL.into_iter().fold(
    Column::new()
      .style(Style::new().width(180.0))
      .child(lock_item),
    |column, session| {
      column.child(
        row(
          cx,
          ui,
          || false,
          cx.signal(false),
          SUB_ROW,
          Row::new()
            .align(Align::Center)
            .child(Text::new(session.label())),
        )
        .on_click(move |_| ui.ask(session)),
      )
    },
  );

  let cascade = move |open: Memo<bool>, top: Box<dyn Fn() -> u32>, column: Column| {
    Column::new()
      .visible(move || open.get())
      .style(move || Style::new().padding_top(top()))
      .child(frame(ui, column))
  };

  PanelWindow::new(output)
    // A fixed size, down to the screen's bottom, so no cascade resizes it.
    .anchors(Edge::Top | Edge::Left | Edge::Bottom)
    .layer(Layer::Overlay)
    .exclusive_zone(0)
    .margins(Margins::new(0, 0, 0, 2))
    .width(MENU_W)
    // Only the menus take clicks; the space beside short cascades lets them through.
    .mask_content(true)
    .namespace("retroism-95-start")
    .style(move || Style::new().font(UI).color(ui.pal().text))
    .child(
      Row::new()
        .align(Align::Start)
        .child(main_column(cx, ui))
        .child(cascade(
          cx.memo(move || ui.cascade.get() == Some(Main::Programs)),
          Box::new(|| 0),
          group_column,
        ))
        .child(cascade(
          cx.memo(move || app_count() > 0),
          Box::new(app_top),
          app_column,
        ))
        .child(cascade(
          cx.memo(move || ui.cascade.get() == Some(Main::Power)),
          Box::new(move || power_top),
          power_column,
        )),
    )
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn apps_land_in_their_first_known_group() {
    let cats = |c: &[&str]| c.iter().map(|c| c.to_string()).collect::<Vec<_>>();
    let app = |name: &str| App {
      id: format!("{name}.desktop"),
      name: name.into(),
      icon: String::new(),
    };
    let lists = [
      (app("kitty"), cats(&["System", "TerminalEmulator"])),
      (app("Firefox"), cats(&["Network", "WebBrowser"])),
      (app("Gimp"), cats(&["Graphics", "2DGraphics"])),
      (app("odd"), cats(&["X-Custom"])),
    ];
    let groups = group_apps(lists.iter().map(|(a, c)| (a.clone(), c.as_slice())));
    let names: Vec<&str> = groups.iter().map(|g| g.0.as_str()).collect();
    assert_eq!(names, ["Graphics", "Internet", "System", "Other"]);
    assert_eq!(groups[2].1[0].name, "kitty");
  }
}
