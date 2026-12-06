//! Dialogs other programs ask for: polkit's password prompt and BlueZ's
//! pairing questions. Each is a card in the middle of a dimmed screen that
//! exists only while a request waits.

use crate::lock::secret;
use crate::theme::*;
use crabshell::prelude::*;

/// As wide as the password field and the card's padding.
const W: f32 = crate::lock::FIELD_W + 48.0;

/// The screen dimmed, with `card` in the middle, holding the keyboard.
fn modal(o: &Output, card: Column, on_escape: impl Fn(&Cx) + 'static) -> PanelWindow {
  PanelWindow::new(o)
    .anchors(Edge::Top | Edge::Bottom | Edge::Left | Edge::Right)
    .layer(Layer::Overlay)
    .exclusive_zone(-1)
    .namespace("glyph-dots-dialog")
    .keyboard_focus(KeyboardFocus::Exclusive)
    .on_key(move |cx, event| {
      if event.key == Key::Escape {
        on_escape(cx);
        return true;
      }
      false
    })
    .style(ROOT.background(BLACK.with_alpha(0.6)))
    .child(
      Column::new()
        .align(Align::Center)
        .justify(Justify::Center)
        .style(Style::new().grow(1.0))
        .child(
          card.style(
            Style::new()
              .width(W)
              .padding(24, 24)
              .radius(32.0)
              .background(CARD)
              .border(1.0, RAISED),
          ),
        ),
    )
}

/// A glyph on a dark disc and a spaced title, the head of every dialog.
fn head(glyph: &'static str, title: &'static str) -> Row {
  Row::new()
    .align(Align::Center)
    .gap(12)
    .child(
      Stack::new()
        .style(
          Style::new()
            .width(40.0)
            .height(40.0)
            .radius(20.0)
            .background(RAISED),
        )
        .child(icon(glyph, 18, INK).style(Style::new().left(11.0).top(11.0))),
    )
    .child(Text::new(title).style(LABEL))
}

/// A wide pill button; `strong` is the white one.
fn action(label: impl IntoProp<String>, strong: bool, click: impl Fn(&Cx) + 'static) -> Button {
  Button::new(
    Text::new(label).style(Style::new().font(caps(10.5, 1.8)).color(if strong {
      BLACK
    } else {
      INK
    })),
  )
  .style(
    Style::new()
      .grow(1.0)
      .basis(0.0)
      .height(44.0)
      .radius(22.0)
      .background(if strong { INK } else { RAISED }),
  )
  .hover_style(Style::new().background(if strong { MUTED } else { LINE }))
  .on_click(click)
}

fn body(text: impl IntoProp<String>, color: Color) -> Text {
  Text::new(text)
    .max_lines(6)
    .elide(Elide::End)
    .style(Style::new().font(sans(15.0)).color(color).width(W - 48.0))
}

// ------------------------------------------------------------------ polkit

pub fn polkit(cx: &Cx, o: &Output) -> PanelWindow {
  let agent = cx.polkit_agent();
  let request = agent.request();
  let entry = cx.signal(String::new());
  let failed = move || {
    request.with(|r| match r.as_ref().map(|r| &r.state) {
      Some(AuthState::Failed { message }) => Some(message.clone()),
      _ => None,
    })
  };
  // A failed try clears what was typed.
  cx.effect(move || {
    if failed().is_some() {
      untrack(|| entry.set(String::new()));
    }
  });
  let send = {
    let agent = agent.clone();
    move |text: &str| {
      let ready = request.with_untracked(|r| {
        matches!(
          r.as_ref().map(|r| &r.state),
          Some(AuthState::Asking { .. } | AuthState::Failed { .. })
        )
      });
      if ready && !text.is_empty() {
        agent.respond(text);
        entry.set(String::new());
      }
    }
  };
  let send = std::rc::Rc::new(send);
  let (cancel, cancel_key) = (agent.clone(), agent.clone());
  let enter = send.clone();
  let card = Column::new()
    .gap(16)
    .child(head("system-lock-screen-symbolic", "AUTHENTICATE"))
    .child(body(
      move || request.with(|r| r.as_ref().map(|r| r.message.clone()).unwrap_or_default()),
      INK,
    ))
    .child(
      Text::new(move || {
        request.with(|r| {
          let r = r.as_ref();
          let who = r
            .and_then(|r| r.identities.first())
            .cloned()
            .unwrap_or_default();
          match r.map(|r| &r.state) {
            Some(AuthState::Busy) => "CHECKING…".into(),
            _ => format!("AS {}", who.to_uppercase()),
          }
        })
      })
      .style(Style::new().font(caps(10.5, 1.8)).color(MUTED)),
    )
    .child(
      body(
        move || request.with(|r| r.as_ref().map(|r| r.info.join("\n")).unwrap_or_default()),
        MUTED,
      )
      .visible(move || request.with(|r| r.as_ref().is_some_and(|r| !r.info.is_empty()))),
    )
    .child(secret(
      cx,
      entry,
      move || failed().is_some(),
      move |t| enter(t),
    ))
    .child(
      Text::new(move || failed().map(|m| m.to_uppercase()).unwrap_or_default())
        .visible(move || failed().is_some())
        .style(Style::new().font(caps(10.5, 1.8)).color(RED)),
    )
    .child(
      Row::new()
        .gap(10)
        .child(action("CANCEL", false, move |_| cancel.cancel()))
        .child(action("AUTHENTICATE", true, move |_| {
          send(&entry.get_untracked())
        })),
    );
  modal(o, card, move |_| cancel_key.cancel())
}

// ----------------------------------------------------------------- pairing

/// Registers the shell's Bluetooth pairing agent as BlueZ's default so
/// pairings started from a phone or `bluetoothctl` also show the dialog.
pub fn bluetooth_pairing(cx: &Cx) -> ReadSignal<Option<PairingRequest>> {
  let agent = cx.bluetooth_agent();
  agent.make_default();
  agent.request()
}

/// A six-digit passkey, as Bluetooth shows it.
fn passkey(n: u32) -> String {
  format!("{n:06}")
}

pub fn pairing(cx: &Cx, o: &Output) -> PanelWindow {
  let agent = cx.bluetooth_agent();
  let request = agent.request();
  let devices = cx.bluetooth().devices();
  let kind = cx.memo(move || request.with(|r| r.as_ref().map(|r| r.kind.clone())));
  let name = move || {
    request.with(|r| {
      let path = r.as_ref().map_or("", |r| r.device.as_str());
      devices
        .with(|d| d.iter().find(|d| d.path == path).map(|d| d.name.clone()))
        .unwrap_or_else(|| "the device".into())
    })
  };
  let code = cx.signal(String::new());
  let typing = move || {
    matches!(
      kind.get(),
      Some(PairingKind::PinCode | PairingKind::Passkey)
    )
  };
  let question = move || {
    let name = name();
    match kind.get() {
      Some(PairingKind::PinCode) => format!("Type the PIN code for {name}."),
      Some(PairingKind::Passkey) => format!("Type the passkey {name} shows."),
      Some(PairingKind::DisplayPinCode { .. } | PairingKind::DisplayPasskey { .. }) => {
        format!("Type this code on {name}, then press Enter there.")
      }
      Some(PairingKind::Confirmation { .. }) => {
        format!("Does {name} show this code?")
      }
      Some(PairingKind::Authorization) => format!("Let {name} pair with this computer?"),
      Some(PairingKind::Service { uuid }) => format!("Let {name} use the service {uuid}?"),
      None => String::new(),
    }
  };
  let shown = move || match kind.get() {
    Some(PairingKind::DisplayPinCode { pin_code }) => Some(pin_code),
    Some(
      PairingKind::DisplayPasskey { passkey: n, .. } | PairingKind::Confirmation { passkey: n },
    ) => Some(passkey(n)),
    _ => None,
  };
  let answer = {
    let agent = agent.clone();
    move || match kind.get_untracked() {
      Some(PairingKind::PinCode) => agent.answer_pin_code(code.get_untracked().trim()),
      Some(PairingKind::Passkey) => {
        if let Ok(n) = code.get_untracked().trim().parse() {
          agent.answer_passkey(n);
        }
      }
      Some(_) => agent.accept(),
      None => {}
    }
  };
  let answer = std::rc::Rc::new(answer);
  let enter = answer.clone();
  let (no, no_key) = (agent.clone(), agent.clone());
  let yes = move || match kind.get() {
    Some(PairingKind::PinCode | PairingKind::Passkey) => "PAIR",
    Some(PairingKind::DisplayPinCode { .. } | PairingKind::DisplayPasskey { .. }) => "DONE",
    Some(PairingKind::Confirmation { .. }) => "CONFIRM",
    _ => "ALLOW",
  };
  let card = Column::new()
    .gap(16)
    .child(head("bluetooth-active-symbolic", "BLUETOOTH PAIRING"))
    .child(body(question, INK))
    .child(
      Text::new(move || shown().unwrap_or_default())
        .visible(move || shown().is_some())
        .style(
          Style::new()
            .font(doto(44.0).letter_spacing(6.0))
            .color(INK)
            .width(W - 48.0)
            .text_align(TextAlign::Center),
        ),
    )
    .child(
      Text::new(move || match kind.get() {
        Some(PairingKind::DisplayPasskey { entered, .. }) => {
          format!("{entered} OF 6 TYPED")
        }
        _ => String::new(),
      })
      .visible(move || matches!(kind.get(), Some(PairingKind::DisplayPasskey { .. })))
      .style(
        Style::new()
          .font(caps(10.5, 1.8))
          .color(MUTED)
          .width(W - 48.0)
          .text_align(TextAlign::Center),
      ),
    )
    .child(
      TextInput::new(code)
        .placeholder(move || {
          if kind.get() == Some(PairingKind::Passkey) {
            "000000"
          } else {
            "PIN"
          }
          .to_owned()
        })
        .max_length(Some(16))
        .focus(typing)
        .on_accept(move |_, _| enter())
        .visible(typing)
        .style(
          Style::new()
            .width(W - 48.0)
            .height(52.0)
            .radius(26.0)
            .padding(0, 20)
            .background(BLACK)
            .border(1.0, LINE)
            .font(doto(26.0))
            .color(INK),
        ),
    )
    .child(
      Row::new()
        .gap(10)
        .child(action("REJECT", false, move |_| no.reject()))
        .child(action(move || yes().to_owned(), true, move |_| answer())),
    );
  // Each request starts with an empty field.
  cx.effect(move || {
    kind.get();
    untrack(|| code.set(String::new()));
  });
  modal(o, card, move |_| no_key.reject())
}
