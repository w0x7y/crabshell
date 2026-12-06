//! Active keyboard layout (US / HE), from Hyprland.

use crabshell::prelude::*;

#[derive(Clone, Copy)]
pub struct Kbd {
  pub layout: Memo<String>,
}

fn label(name: &str) -> String {
  match name {
    "Hebrew" => "HE".into(),
    "English (US)" => "US".into(),
    "" => "??".into(),
    name => name.chars().take(2).collect::<String>().to_uppercase(),
  }
}

impl Kbd {
  pub fn new(cx: &Cx) -> Kbd {
    let layouts = cx.hyprland().keyboard_layouts();
    Kbd {
      layout: cx.memo(move || layouts.with(|l| l.as_ref().map_or_else(|| "US".into(), |l| label(&l.current_name)))),
    }
  }

  pub fn next(self, cx: &Cx) {
    cx.hyprland().next_keyboard_layout();
  }
}
