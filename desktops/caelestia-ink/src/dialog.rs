//! Dialogs other programs ask for: polkit's password and BlueZ's pairing
//! questions. One paper card in the middle of the screen, there only while
//! a request waits; it takes the keyboard and Escape says no.

use crate::shape::RADIUS;
use crate::theme::*;
use crate::{Motion, State};
use crabshell::prelude::*;

const WIDTH: f32 = 400.0;
const PAD: u32 = 24;
const INNER: f32 = WIDTH - 2.0 * PAD as f32;
const FIELD_H: f32 = 44.0;

/// Whether polkit or BlueZ is waiting on the user. Asking for the agents
/// registers them, so this runs once at start.
pub fn pending(cx: &Cx) -> Memo<bool> {
  let polkit = cx.polkit_agent().request();
  let agent = cx.bluetooth_agent();
  // Answer pairings that bluetoothctl or a device starts, too.
  agent.make_default();
  let pairing = agent.request();
  cx.memo(move || polkit.with(Option::is_some) || pairing.with(Option::is_some))
}

/// Escape says no, and Enter says yes to a question with nothing to type.
pub fn key(cx: &Cx, event: &KeyEvent) -> bool {
  let polkit = cx.polkit_agent();
  let bt = cx.bluetooth_agent();
  let asking = polkit.request().with_untracked(Option::is_some);
  match event.key {
    Key::Escape if asking => polkit.cancel(),
    Key::Escape => bt.reject(),
    Key::Enter if !asking && !typed(&bt) => bt.accept(),
    _ => return false,
  }
  true
}

/// Whether the pairing request wants a code typed.
fn typed(bt: &BluetoothAgent) -> bool {
  bt.request().with_untracked(|r| {
    r.as_ref()
      .is_some_and(|r| matches!(r.kind, PairingKind::PinCode | PairingKind::Passkey))
  })
}

/// The card's frame: an icon in a disc, a title and a message, then
/// `body`, an error line and the buttons.
fn card(
  glyph: impl Fn() -> IconSource + 'static,
  title: impl Fn() -> String + 'static,
  message: impl Fn() -> String + 'static,
  body: impl Widget + 'static,
  error: impl Fn() -> String + Copy + 'static,
  buttons: Row,
) -> Column {
  Column::new()
    .gap(14)
    .padding(PAD, PAD)
    .style(
      Style::new()
        .width(WIDTH)
        .background(SURFACE)
        .radius(RADIUS)
        .shadow(Shadow::new(0.0, 8.0, 32.0, INK.with_alpha(0.18))),
    )
    .child(
      Row::new()
        .gap(12)
        .align(Align::Center)
        .child(
          Stack::new()
            .style(
              Style::new()
                .width(40.0)
                .height(40.0)
                .radius(20.0)
                .background(PILL),
            )
            .child(
              Icon::new(glyph)
                .fallback("dialog-password-symbolic")
                .size(20)
                .tint(INK)
                .style(
                  Style::new()
                    .align_self(Align::Center)
                    .justify_self(Align::Center),
                ),
            ),
        )
        .child(
          Text::new(title).elide(Elide::End).style(
            Style::new()
              .font(medium(17.0))
              .color(INK)
              .max_width(INNER - 52.0),
          ),
        ),
    )
    .child(
      Text::new(message)
        .max_lines(6)
        .elide(Elide::End)
        .style(Style::new().font(sans(14.0)).color(MUTED).max_width(INNER)),
    )
    .child(body)
    .child(
      Text::new(error)
        .max_lines(2)
        .style(CAPTION.color(ACCENT).max_width(INNER))
        .visible(move || !error().is_empty()),
    )
    .child(buttons)
}

/// A pill field for a password or a code.
fn field(input: TextInput) -> Row {
  Row::new()
    .align(Align::Center)
    .gap(10)
    .padding(0, 16)
    .style(
      Style::new()
        .width(INNER)
        .height(FIELD_H)
        .radius(FIELD_H / 2.0)
        .background(CARD),
    )
    .child(input.style(Style::new().grow(1.0).font(sans(15.0)).color(INK)))
}

fn button(label: &'static str, primary: bool) -> Button {
  let (bg, fg, hover) = if primary {
    (ACCENT, ON_ACCENT, ACCENT_DEEP)
  } else {
    (CARD, INK, HOVER)
  };
  Button::new(Text::new(label).style(Style::new().font(medium(14.0)).color(fg)))
    .style(
      Style::new()
        .height(38.0)
        .padding(0, 18)
        .radius(19.0)
        .background(bg)
        .transition(FADE),
    )
    .hover_style(Style::new().background(hover))
}

/// The buttons, at the card's right.
fn buttons(all: Vec<Button>) -> Row {
  all.into_iter().fold(
    Row::new()
      .gap(8)
      .style(Style::new().width(INNER))
      .child(Spacer::new()),
    Row::child,
  )
}

// ------------------------------------------------------------------ polkit

fn polkit(cx: &Cx) -> Column {
  let agent = cx.polkit_agent();
  let request = agent.request();
  let text = cx.signal(String::new());
  // A new request, or a wrong try, starts with an empty field.
  let failed = cx.memo(move || {
    request.with(|r| {
      r.as_ref()
        .is_some_and(|r| matches!(r.state, AuthState::Failed { .. }))
    })
  });
  cx.effect(move || {
    if request.with(Option::is_none) || failed.get() {
      untrack(|| text.set(String::new()));
    }
  });
  let state = move || request.with(|r| r.as_ref().map(|r| r.state.clone()));
  let asking = move || {
    matches!(
      state(),
      Some(AuthState::Asking { .. } | AuthState::Failed { .. })
    )
  };
  let error = move || {
    request.with(|r| {
      let Some(r) = r else { return String::new() };
      match &r.state {
        AuthState::Failed { .. } => "Wrong password, try again".into(),
        AuthState::Busy => "Checking…".into(),
        _ => r.errors.last().cloned().unwrap_or_default(),
      }
    })
  };
  let respond = agent.clone();
  let submit = move |answer: String| {
    if asking() && !answer.is_empty() {
      text.set(String::new());
      respond.respond(answer);
    }
  };
  let submit_btn = submit.clone();
  let cancel = agent.clone();
  let input = TextInput::new(text)
    .password(move || !matches!(state(), Some(AuthState::Asking { visible: true, .. })))
    .max_length(Some(256))
    .placeholder(move || match state() {
      Some(AuthState::Asking { message, .. }) => {
        let m = message.trim().trim_end_matches(':').trim().to_owned();
        if m.is_empty() { "Password".into() } else { m }
      }
      _ => "Password".into(),
    })
    .read_only(move || !asking())
    .focus(move || request.with(Option::is_some))
    .on_accept(move |_, t| submit(t.to_owned()));
  card(
    move || {
      request.with(|r| {
        r.as_ref()
          .and_then(|r| IconSource::parse(&r.icon_name))
          .unwrap_or_else(|| named("dialog-password-symbolic"))
      })
    },
    || "Authentication required".into(),
    move || {
      request.with(|r| {
        r.as_ref().map_or_else(String::new, |r| {
          let who = r
            .identities
            .first()
            .map_or_else(String::new, |u| format!("\nAuthenticating as {u}."));
          format!("{}{who}", r.message.trim())
        })
      })
    },
    field(input),
    error,
    buttons(vec![
      button("Cancel", false).on_click(move |_| cancel.cancel()),
      button("Authenticate", true).on_click(move |_| submit_btn(text.get_untracked())),
    ]),
  )
}

// --------------------------------------------------------------- bluetooth

fn pairing(cx: &Cx) -> Column {
  let agent = cx.bluetooth_agent();
  let request = agent.request();
  let devices = cx.bluetooth().devices();
  let code = cx.signal(String::new());
  cx.effect(move || {
    request.with(|_| ());
    untrack(|| code.set(String::new()));
  });
  let kind = move || request.with(|r| r.as_ref().map(|r| r.kind.clone()));
  let name = move || {
    request.with(|r| {
      let path = r.as_ref().map(|r| r.device.as_str()).unwrap_or_default();
      devices.with(|d| {
        d.iter()
          .find(|d| d.path == path)
          .map_or_else(|| "the device".into(), |d| d.name.clone())
      })
    })
  };
  let typed = move || matches!(kind(), Some(PairingKind::PinCode | PairingKind::Passkey));
  let shown = move || {
    matches!(
      kind(),
      Some(PairingKind::DisplayPinCode { .. } | PairingKind::DisplayPasskey { .. })
    )
  };
  let big = move || match kind() {
    Some(PairingKind::DisplayPinCode { pin_code }) => pin_code,
    Some(PairingKind::DisplayPasskey { passkey, .. } | PairingKind::Confirmation { passkey }) => {
      format!("{passkey:06}")
    }
    _ => String::new(),
  };
  let answer = agent.clone();
  let submit = move |text: &str| {
    let text = text.trim();
    match kind() {
      Some(PairingKind::PinCode) if !text.is_empty() => answer.answer_pin_code(text),
      Some(PairingKind::Passkey) => match text.parse() {
        Ok(n) => answer.answer_passkey(n),
        Err(_) => return,
      },
      Some(PairingKind::PinCode) => return,
      _ => answer.accept(),
    }
    code.set(String::new());
  };
  let submit_btn = submit.clone();
  let reject = agent.clone();
  let body = Column::new()
    .child(
      Text::new(big)
        .style(
          Style::new()
            .width(INNER)
            .text_align(TextAlign::Center)
            .font(mono(36.0).features(&[FontFeature::TABULAR_NUMBERS]))
            .color(INK),
        )
        .visible(move || !big().is_empty()),
    )
    .child(
      field(
        TextInput::new(code)
          .max_length(Some(16))
          .placeholder(move || {
            if matches!(kind(), Some(PairingKind::Passkey)) {
              "Six digits".into()
            } else {
              "PIN code".into()
            }
          })
          .focus(typed)
          .on_accept(move |_, t| submit(t)),
      )
      .visible(typed),
    );
  card(
    || named("bluetooth-symbolic"),
    move || format!("Pair with {}", name()),
    move || match kind() {
      Some(PairingKind::Confirmation { .. }) => {
        "Check that this passkey is the one the device shows.".into()
      }
      Some(PairingKind::PinCode) => "Type the device's PIN code.".into(),
      Some(PairingKind::Passkey) => "Type the passkey the device shows.".into(),
      Some(PairingKind::DisplayPinCode { .. } | PairingKind::DisplayPasskey { .. }) => {
        "Type this code on the device, then press its Enter key.".into()
      }
      Some(PairingKind::Authorization) => "It asks to pair with this computer.".into(),
      Some(PairingKind::Service { uuid }) => format!("It asks to use the service {uuid}."),
      None => String::new(),
    },
    body,
    String::new,
    buttons(vec![
      button("Reject", false)
        .on_click(move |_| reject.reject())
        .visible(move || !shown()),
      button("Accept", true)
        .on_click(move |_| submit_btn(&code.get_untracked()))
        .visible(move || !shown()),
      // A shown code goes once the device answers; this only hides it.
      button("Done", true)
        .on_click(move |cx| cx.bluetooth_agent().accept())
        .visible(shown),
    ]),
  )
}

/// Both dialogs, centered on the screen; polkit's first when both wait.
/// They fade and rise in with `m.dialog`.
pub fn view(cx: &Cx, s: State, m: Motion) -> Stack {
  let polkit_on = cx.polkit_agent().request();
  let pairing_on = cx.bluetooth_agent().request();
  let polkit_shown = move || polkit_on.with(Option::is_some);
  // The card goes as soon as its request does; only the dimming fades out.
  Stack::new()
    .style(move || {
      let (w, h) = m.size.get();
      let p = m.dialog.get();
      Style::new()
        .left(0.0)
        .top(0.0)
        .width(w)
        .height(h)
        .background(INK.with_alpha(0.12 * p))
    })
    .visible(move || m.dialog.get() > 0.001 || s.pending.get())
    .child(
      Column::new()
        .align(Align::Center)
        .justify(Justify::Center)
        .style(move || {
          let (w, h) = m.size.get();
          let p = m.dialog.get();
          Style::new()
            .left(0.0)
            .top(0.0)
            .width(w)
            .height(h)
            .opacity(p)
            .translate(0.0, (1.0 - p) * 24.0)
        })
        .child(polkit(cx).visible(polkit_shown))
        .child(pairing(cx).visible(move || !polkit_shown() && pairing_on.with(Option::is_some))),
    )
}
