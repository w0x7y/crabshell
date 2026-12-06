//! The prompts that take over the island: polkit asking for a password, and
//! Bluetooth asking about a pairing. The island springs to each prompt's
//! size and holds the keyboard while it shows; with nothing asked, neither
//! has a surface of its own.

use crate::theme::*;
use crabshell::prelude::*;

/// Every prompt's width, the toast's.
pub const W: f32 = 440.0;
const INNER: f32 = W - 44.0;

/// A glyph in a colored circle and a title.
fn title(glyph: &'static str, color: Color, text: impl Fn() -> String + 'static) -> Row {
  Row::new()
    .gap(12)
    .align(Align::Center)
    .child(
      Row::new()
        .align(Align::Center)
        .justify(Justify::Center)
        .style(
          Style::new()
            .width(34.0)
            .height(34.0)
            .radius(17.0)
            .background(color),
        )
        .child(symbol(glyph, 17.0)),
    )
    .child(
      Text::new(text)
        .ellipsis(true)
        .style(TITLE.grow(1.0).shrink(1.0).min_width(0.0)),
    )
}

fn body(text: impl Fn() -> String + 'static) -> Text {
  Text::new(text)
    .max_lines(4)
    .ellipsis(true)
    .style(SECONDARY.font(text_font()).width(INNER))
}

fn text_font() -> Font {
  text(13.0, 500)
}

/// A text field in the launcher's search-field look.
fn field(input: TextInput) -> Row {
  Row::new()
    .align(Align::Center)
    .padding(0, 14)
    .style(
      Style::new()
        .width(INNER)
        .height(42.0)
        .radius(12.0)
        .background(FILL),
    )
    .child(input.style(Style::new().grow(1.0).font(text(15.0, 500)).color(TEXT)))
}

fn button(
  label: impl Fn() -> String + 'static,
  primary: bool,
  enabled: impl Fn() -> bool + Copy + 'static,
  click: impl Fn(&Cx) + 'static,
) -> Button {
  Button::new(Text::new(label).style(Style::new().font(text(13.0, 600))))
    .style(move || {
      Style::new()
        .width((INNER - 10.0) / 2.0)
        .height(38.0)
        .radius(12.0)
        .background(if primary { BLUE } else { FILL2 })
        .color(TEXT)
        .opacity(if enabled() { 1.0 } else { 0.4 })
        .transition(Transition::new(120))
    })
    .hover_style(Style::new().background(if primary { BLUE } else { FILL3 }))
    .pressed_style(Style::new().scale(0.97))
    .on_click(move |cx| {
      if enabled() {
        click(cx)
      }
    })
}

fn buttons(no: Button, yes: Button) -> Row {
  Row::new()
    .gap(10)
    .style(Style::new().width(INNER).padding_top(4))
    .child(no)
    .child(yes)
}

fn panel() -> Column {
  Column::new()
    .gap(14)
    .padding(18, 22)
    .style(Style::new().width(W))
}

/// polkit's request: what it is for, the password field, and what went
/// wrong on the last try.
pub fn polkit(cx: &Cx, shown: Memo<bool>) -> Column {
  let agent = cx.polkit_agent();
  let request = agent.request();
  // The parts of the request the prompt shows.
  let message = cx.memo(move || request.with(|r| r.as_ref().map(|r| r.message.clone())));
  let users = cx.memo(move || request.with(|r| r.as_ref().map(|r| r.identities.clone())));
  let state = cx.memo(move || request.with(|r| r.as_ref().map(|r| r.state.clone())));
  let info = cx.memo(move || request.with(|r| r.as_ref().and_then(|r| r.info.last().cloned())));
  let entry = cx.signal(String::new());
  let asking = move || {
    matches!(
      state.get(),
      Some(AuthState::Asking { .. } | AuthState::Failed { .. })
    )
  };
  // A new request starts with an empty field.
  cx.on_change(move || message.get(), move |_, _| entry.set(String::new()));
  let send = {
    let agent = agent.clone();
    move || {
      if untrack(asking) && !entry.with_untracked(String::is_empty) {
        agent.respond(entry.get_untracked());
        entry.set(String::new());
      }
    }
  };
  let send2 = send.clone();
  let cancel = agent.clone();
  let notice = move || match state.get() {
    Some(AuthState::Failed { message }) => Some((message, RED)),
    Some(AuthState::Busy) => Some(("Checking…".into(), TEXT2)),
    _ => info.get().map(|line| (line, TEXT2)),
  };
  panel()
    .child(title("shield-check-fill", ORANGE, || {
      "Authentication Required".into()
    }))
    .child(body(move || message.get().unwrap_or_default()))
    .child(
      Button::new(
        Text::new(move || match users.get().unwrap_or_default().as_slice() {
          [] => String::new(),
          [one] => format!("As {one}"),
          [one, ..] => format!("As {one} · click for another user"),
        })
        .style(CAPTION.width(INNER)),
      )
      .on_click(move |_| {
        if let Some(name) = users.get_untracked().and_then(|u| u.get(1).cloned()) {
          agent.pick_identity(&name);
        }
      }),
    )
    .child(field(
      TextInput::new(entry)
        .password(move || !matches!(state.get(), Some(AuthState::Asking { visible: true, .. })))
        .max_length(Some(256))
        .read_only(move || !asking())
        .placeholder("Password")
        .focus(move || shown.get())
        .on_accept(move |_, _| send()),
    ))
    .child(
      Text::new(move || notice().map(|(t, _)| t).unwrap_or_default())
        .max_lines(2)
        .ellipsis(true)
        .style(move || {
          CAPTION
            .color(notice().map_or(TEXT2, |(_, c)| c))
            .width(INNER)
        })
        .visible(move || notice().is_some()),
    )
    .child(buttons(
      button(|| "Cancel".into(), false, || true, move |_| cancel.cancel()),
      button(
        || "Authenticate".into(),
        true,
        move || asking() && !entry.with(String::is_empty),
        move |_| send2(),
      ),
    ))
}

/// What BlueZ asks while pairing: a code to compare or type, or a yes.
pub fn pairing(cx: &Cx, shown: Memo<bool>) -> Column {
  let agent = cx.bluetooth_agent();
  let request = agent.request();
  let devices = cx.bluetooth().devices();
  let entry = cx.signal(String::new());
  let kind = cx.memo(move || request.with(|r| r.as_ref().map(|r| r.kind.clone())));
  cx.on_change(move || kind.get(), move |_, _| entry.set(String::new()));
  let name = move || {
    let path = request.with(|r| r.as_ref().map(|r| r.device.clone()).unwrap_or_default());
    devices.with(|d| {
      d.iter()
        .find(|d| d.path == path && !d.name.is_empty())
        .map(|d| d.name.clone())
    })
  };
  let typing = move || {
    matches!(
      kind.get(),
      Some(PairingKind::PinCode | PairingKind::Passkey)
    )
  };
  let code = move || match kind.get() {
    Some(PairingKind::DisplayPinCode { pin_code }) => Some(pin_code),
    Some(PairingKind::DisplayPasskey { passkey, .. } | PairingKind::Confirmation { passkey }) => {
      Some(format!("{passkey:06}"))
    }
    _ => None,
  };
  let question = move || match kind.get() {
    Some(PairingKind::PinCode) => "Enter the device's PIN code.".into(),
    Some(PairingKind::Passkey) => "Enter the passkey the device shows.".into(),
    Some(PairingKind::DisplayPinCode { .. }) => {
      "Type this code on the device, then press Enter there.".into()
    }
    Some(PairingKind::DisplayPasskey { entered, .. }) => {
      format!("Type this passkey on the device. {entered} of 6 typed.")
    }
    Some(PairingKind::Confirmation { .. }) => "Pair if the device shows the same passkey.".into(),
    Some(PairingKind::Authorization) => "The device wants to pair with this computer.".into(),
    Some(PairingKind::Service { uuid }) => {
      format!("The device wants to use a service ({uuid}).")
    }
    None => String::new(),
  };
  let answer = {
    let agent = agent.clone();
    move || match kind.get_untracked() {
      Some(PairingKind::PinCode) => agent.answer_pin_code(&entry.get_untracked()),
      Some(PairingKind::Passkey) => {
        if let Ok(p) = entry.get_untracked().trim().parse() {
          agent.answer_passkey(p);
        }
      }
      _ => agent.accept(),
    }
  };
  let answer2 = answer.clone();
  let reject = agent.clone();
  let can_answer = move || !typing() || !entry.with(|e| e.trim().is_empty());
  let showing_only = move || {
    matches!(
      kind.get(),
      Some(PairingKind::DisplayPinCode { .. } | PairingKind::DisplayPasskey { .. })
    )
  };

  panel()
    .child(title("bluetooth-fill", BLUE, move || {
      name().map_or("Bluetooth Pairing".into(), |n| format!("Pair with {n}"))
    }))
    .child(body(question))
    .child(
      Text::new(move || code().unwrap_or_default())
        .style(
          Style::new()
            .font(display(40.0, 600).letter_spacing(6.0))
            .color(TEXT)
            .width(INNER)
            .text_align(TextAlign::Center)
            .padding(4, 0),
        )
        .visible(move || code().is_some()),
    )
    .child(
      field(
        TextInput::new(entry)
          .max_length(Some(16))
          .placeholder(move || {
            if matches!(kind.get(), Some(PairingKind::Passkey)) {
              "Six digits"
            } else {
              "PIN code"
            }
            .to_string()
          })
          .focus(move || shown.get() && typing())
          .on_accept(move |_, _| answer()),
      )
      .visible(typing),
    )
    .child(buttons(
      button(|| "Cancel".into(), false, || true, move |_| reject.reject()),
      button(
        move || if showing_only() { "Done" } else { "Pair" }.to_string(),
        true,
        can_answer,
        move |_| answer2(),
      ),
    ))
}
