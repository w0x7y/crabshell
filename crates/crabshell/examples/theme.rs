//! A bar whose colors, font and spacing reload live from a JSON file, with
//! no Rust rebuild or shell restart.
//!
//! ```sh
//! cargo run --release -p crabshell --example theme
//! ```
//!
//! Edit `$XDG_CONFIG_HOME/crabshell/theme.json` (or the file named by
//! `CRABSHELL_THEME`) while the bar runs:
//!
//! ```sh
//! printf '{"name":"crimson","background":"#2b0f18","accent":"#f38ba8","font":"DejaVu Sans"}\n' \
//!   > "${XDG_CONFIG_HOME:-$HOME/.config}/crabshell/theme.json"
//! ```
//!
//! Missing fields keep their defaults, malformed JSON logs once and keeps
//! the last valid theme, and nothing wakes while the file is untouched.

use std::ffi::OsString;
use std::path::PathBuf;

use crabshell::prelude::*;
use serde::{Deserialize, Serialize};

/// The theme loaded from JSON: hex strings (`"#1e1e2e"` or `"#1e1e2ee0"`)
/// or `{ "r", "g", "b", "a" }` objects both deserialize into [`Color`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
  /// Display label shown on the bar.
  pub name: String,
  /// Bar background.
  pub background: Color,
  /// Pill / card surface behind labels.
  pub surface: Color,
  /// Primary foreground text color.
  pub text: Color,
  /// Muted secondary text color.
  pub muted: Color,
  /// Accent pill background.
  pub accent: Color,
  /// Text color on top of `accent`.
  pub accent_text: Color,
  /// Font family name, interned at runtime through [`Font::named`].
  pub font: String,
  /// Base font size in logical pixels.
  pub font_size: f32,
  /// Corner radius for pills in logical pixels.
  pub radius: f32,
  /// Bar height in logical pixels.
  pub height: u32,
  /// Color fade duration in milliseconds (`0` snaps immediately).
  pub transition_ms: u32,
}

impl Default for Theme {
  fn default() -> Self {
    Self::dark()
  }
}

impl Theme {
  /// Default dark palette.
  pub fn dark() -> Self {
    Self {
      name: String::from("mocha"),
      background: Color::hex("#1e1e2e"),
      surface: Color::hex("#313244"),
      text: Color::hex("#cdd6f4"),
      muted: Color::hex("#a6adc8"),
      accent: Color::hex("#89b4fa"),
      accent_text: Color::hex("#11111b"),
      font: String::from("sans-serif"),
      font_size: 13.0,
      radius: 8.0,
      height: 36,
      transition_ms: 150,
    }
  }

  /// Built-in light palette toggled by clicking the accent pill.
  pub fn light() -> Self {
    Self {
      name: String::from("latte"),
      background: Color::hex("#eff1f5"),
      surface: Color::hex("#dce0e8"),
      text: Color::hex("#4c4f69"),
      muted: Color::hex("#6c6f85"),
      accent: Color::hex("#1e66f5"),
      accent_text: Color::hex("#ffffff"),
      font: String::from("sans-serif"),
      font_size: 13.0,
      radius: 8.0,
      height: 36,
      transition_ms: 150,
    }
  }

  fn fade(&self, style: Style) -> Style {
    if self.transition_ms > 0 {
      style.transition(Transition::new(self.transition_ms))
    } else {
      style
    }
  }
}

/// Where the theme file lives: `CRABSHELL_THEME`, else
/// `$XDG_CONFIG_HOME/crabshell/theme.json`, else `$HOME/.config/crabshell/theme.json`.
pub fn theme_path() -> PathBuf {
  theme_path_from(
    std::env::var_os("CRABSHELL_THEME"),
    std::env::var_os("XDG_CONFIG_HOME"),
    std::env::var_os("HOME"),
  )
}

pub fn theme_path_from(
  explicit: Option<OsString>,
  config_home: Option<OsString>,
  home: Option<OsString>,
) -> PathBuf {
  if let Some(path) = explicit.filter(|value| !value.is_empty()) {
    return PathBuf::from(path);
  }
  let base = config_home
    .filter(|value| !value.is_empty())
    .map(PathBuf::from)
    .or_else(|| {
      home
        .filter(|value| !value.is_empty())
        .map(|home| PathBuf::from(home).join(".config"))
    })
    .unwrap_or_else(|| PathBuf::from("."));
  base.join("crabshell/theme.json")
}

#[allow(dead_code, reason = "the tests build the bar, not main")]
fn main() {
  crabshell::run(|cx| {
    let theme = cx.json_file(theme_path(), Theme::default());
    cx.per_output(move |cx, output| bar(cx, output, theme));
  });
}

/// The themed bar on `output`, driven live by `theme`.
pub fn bar(_cx: &Cx, output: &Output, theme: Signal<Theme>) -> PanelWindow {
  let output_name = output.name();
  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(move || theme.with(|t| t.height.clamp(20, 120)))
    .style(move || {
      theme.with(|t| {
        t.fade(
          Style::new()
            .background(t.background)
            .color(t.text)
            .font(Font::named(&t.font, t.font_size)),
        )
      })
    })
    .child(
      Row::new()
        .padding(4, 10)
        .gap(8)
        .align(Align::Center)
        .child(
          Button::new(Text::new(move || theme.with(|t| t.name.clone())))
            .style(move || {
              theme.with(|t| {
                t.fade(
                  Style::new()
                    .background(t.accent)
                    .color(t.accent_text)
                    .radius(t.radius)
                    .padding(3, 10)
                    .font(Font::named(&t.font, t.font_size).weight(600)),
                )
              })
            })
            .on_click(move |_| {
              theme.update(|current| {
                *current = if current.name == "latte" {
                  Theme::dark()
                } else {
                  Theme::light()
                };
              });
            }),
        )
        .child(
          Row::new()
            .style(move || {
              theme.with(|t| {
                t.fade(
                  Style::new()
                    .background(t.surface)
                    .radius(t.radius)
                    .padding(3, 10),
                )
              })
            })
            .child(Text::new(move || {
              theme.with(|t| format!("bg {}  accent {}", t.background, t.accent))
            })),
        )
        .child(Spacer::new())
        .child(
          Text::new(move || theme.with(|t| format!("{} · {}", t.font, output_name))).style(
            move || {
              theme.with(|t| {
                t.fade(
                  Style::new()
                    .color(t.muted)
                    .font(Font::named(&t.font, (t.font_size - 1.0).max(9.0))),
                )
              })
            },
          ),
        ),
    )
}
