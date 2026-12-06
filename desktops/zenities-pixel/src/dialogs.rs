//! Dialogs that answer the system: polkit's password prompt and Bluetooth
//! pairing. Each exists only while a request waits, centered on the
//! focused output.

use crate::pixel;
use crate::theme::*;
use crabshell::prelude::*;

const WIDTH: f32 = pxf(180.0);
const TEXT_W: f32 = WIDTH - pxf(12.0);

/// Registers the polkit agent and the Bluetooth pairing agent, and shows a
/// dialog while either asks something.
pub fn host(cx: &Cx) {
  let focused = cx.focused_output();
  let auth = cx.polkit_agent().request();
  let bluetooth = cx.bluetooth_agent();
  // BlueZ then asks this shell about pairings a device or another
  // program starts, too.
  bluetooth.make_default();
  let pairing = bluetooth.request();
  cx.per_output(move |cx, output| {
    let name = output.name();
    let here = cx.memo(move || focused.with(|f| f.as_deref().is_none_or(|f| f == name)));
    let (at, at2) = (output.clone(), output.clone());
    cx.lazy_window(
      move || auth.with(Option::is_some) && here.get(),
      move |cx| polkit(cx, &at),
    );
    cx.lazy_window(
      move || pairing.with(Option::is_some) && here.get(),
      move |cx| pair(cx, &at2),
    );
    Vec::<PanelWindow>::new()
  });
}

/// A centered card that takes every key while it shows. Escape runs
/// `escape`.
fn dialog(output: &Output, content: Column, escape: impl Fn(&Cx) + 'static) -> PanelWindow {
  PanelWindow::new(output)
    .layer(Layer::Overlay)
    .exclusive_zone(-1)
    .keyboard_focus(KeyboardFocus::Exclusive)
    .fit_content(true)
    .namespace("zenities-dialog")
    .style(Style::new().font(BODY).color(TEXT))
    .on_key(move |cx, event| {
      if event.key != Key::Escape {
        return false;
      }
      escape(cx);
      true
    })
    .child(
      content
        .style(CARD.width(WIDTH))
        .padding(px(6), px(6))
        .gap(px(4)),
    )
}

fn title(bitmap: pixel::Bitmap, text: &'static str) -> Row {
  Row::new()
    .gap(px(5))
    .align(Align::Center)
    .child(pixel::fixed(bitmap, pxf(1.0), TAN))
    .child(Text::new(text).style(ink(TAN)))
}

fn button(label: &'static str, lit: bool, click: impl Fn(&Cx) + 'static) -> Button {
  Button::new(Text::new(label).style(ink(if lit { INK } else { TEXT })))
    .style(
      Style::new()
        .background(if lit { TEAL } else { TILE })
        .radius(TILE_RADIUS)
        .padding(px(2), px(6)),
    )
    .hover_style(Style::new().background(if lit { SAGE } else { TILE_HOVER }))
    .on_click(click)
}

fn field(text: Signal<String>, hidden: impl Fn() -> bool + 'static) -> TextInput {
  TextInput::new(text)
    .password(hidden)
    .focus(true)
    .selection_color(TEAL.with_alpha(0.4))
    .style(TILE_BOX.padding(px(3), px(5)).width(TEXT_W).color(TEXT))
}

/// polkit's request: what wants the rights, the password, and what went
/// wrong.
fn polkit(cx: &Cx, output: &Output) -> PanelWindow {
  let agent = cx.polkit_agent();
  let request = agent.request();
  let text = cx.signal(String::new());
  let state = cx.memo(move || request.with(|r| r.as_ref().map(|r| r.state.clone())));
  let prompt = cx.memo(move || match state.get() {
    Some(AuthState::Asking { message, .. }) => {
      let m = message.trim().trim_end_matches(':').trim().to_lowercase();
      if m.is_empty() { "password".into() } else { m }
    }
    _ => "password".into(),
  });
  let status = cx.memo(move || match state.get() {
    Some(AuthState::Busy) => ("checking…".to_owned(), MUTED),
    Some(AuthState::Waiting) => ("starting…".to_owned(), MUTED),
    Some(AuthState::Failed { message }) if message.is_empty() => {
      ("wrong password".to_owned(), PEACH)
    }
    Some(AuthState::Failed { message }) => (message, PEACH),
    _ => request.with(|r| {
      let r = r.as_ref();
      match r.and_then(|r| r.errors.last().cloned()) {
        Some(error) => (error, PEACH),
        None => (
          r.and_then(|r| r.info.last().cloned()).unwrap_or_default(),
          MUTED,
        ),
      }
    }),
  });
  let respond = {
    let agent = agent.clone();
    move |_: &Cx| {
      if matches!(state.get_untracked(), Some(AuthState::Asking { .. })) {
        agent.respond(text.get_untracked());
        text.set(String::new());
      }
    }
  };
  let (cancel, cancel_key) = (agent.clone(), agent);
  let content = Column::new()
    .child(title(pixel::LOCK, "authenticate"))
    .child(
      Text::new(move || {
        request
          .with(|r| r.as_ref().map(|r| r.message.clone()))
          .unwrap_or_default()
      })
      .max_lines(4)
      .elide(Elide::End)
      .style(ink(TEXT).width(TEXT_W)),
    )
    .child(
      Text::new(move || {
        request
          .with(|r| r.as_ref().map(|r| r.action_id.clone()))
          .unwrap_or_default()
      })
      .elide(Elide::Middle)
      .style(ink(MUTED).max_width(TEXT_W)),
    )
    .child(Text::new(move || prompt.get()).style(ink(TAN).padding_top(px(3))))
    .child(
      field(text, move || {
        !matches!(state.get(), Some(AuthState::Asking { visible: true, .. }))
      })
      .on_accept({
        let respond = respond.clone();
        move |cx, _| respond(cx)
      }),
    )
    .child(
      Text::new(move || status.get().0)
        .max_lines(2)
        .elide(Elide::End)
        .style(move || ink(status.get().1).width(TEXT_W)),
    )
    .child(
      Row::new()
        .gap(px(4))
        .justify(Justify::End)
        .style(Style::new().width(TEXT_W))
        .child(button("cancel", false, move |_| cancel.cancel()))
        .child(button("ok", true, respond)),
    );
  dialog(output, content, move |_| cancel_key.cancel())
}

/// What BlueZ asks while pairing: a code to confirm, show or type, or a
/// yes or no.
fn pair(cx: &Cx, output: &Output) -> PanelWindow {
  let agent = cx.bluetooth_agent();
  let request = agent.request();
  let devices = cx.bluetooth().devices();
  let code = cx.signal(String::new());
  let error = cx.signal(String::new());
  let kind = cx.memo(move || request.with(|r| r.as_ref().map(|r| r.kind.clone())));
  let device = cx.memo(move || {
    let path = request.with(|r| r.as_ref().map(|r| r.device.clone()).unwrap_or_default());
    devices
      .with(|all| all.iter().find(|d| d.path == path).map(|d| d.name.clone()))
      .unwrap_or(path)
  });
  let asks_code = move || {
    matches!(
      kind.get(),
      Some(PairingKind::PinCode | PairingKind::Passkey)
    )
  };
  let shows_code = move || {
    matches!(
      kind.get(),
      Some(PairingKind::DisplayPinCode { .. } | PairingKind::DisplayPasskey { .. })
    )
  };
  let question = cx.memo(move || {
    let name = device.get();
    match kind.get() {
      Some(PairingKind::Confirmation { passkey }) => {
        format!("does {name} show {passkey:06}?")
      }
      Some(PairingKind::PinCode) => format!("enter the pin for {name}"),
      Some(PairingKind::Passkey) => format!("enter the passkey {name} shows"),
      Some(PairingKind::DisplayPinCode { pin_code }) => {
        format!("type {pin_code} on {name}")
      }
      Some(PairingKind::DisplayPasskey { passkey, entered }) => {
        format!("type {passkey:06} on {name}, then enter ({entered}/6)")
      }
      Some(PairingKind::Authorization) => format!("pair with {name}?"),
      Some(PairingKind::Service { uuid }) => format!("let {name} use service {uuid}?"),
      None => String::new(),
    }
  });
  let answer = {
    let agent = agent.clone();
    move |_: &Cx| {
      let typed = code.get_untracked();
      let typed = typed.trim();
      match kind.get_untracked() {
        Some(PairingKind::PinCode) => {
          let fits =
            (1..=16).contains(&typed.len()) && typed.bytes().all(|b| b.is_ascii_alphanumeric());
          if !fits {
            return error.set("1 to 16 letters and digits".into());
          }
          agent.answer_pin_code(typed);
        }
        Some(PairingKind::Passkey) => match typed.parse::<u32>() {
          Ok(n) if n <= 999_999 && !typed.is_empty() => agent.answer_passkey(n),
          _ => return error.set("six digits".into()),
        },
        _ => agent.accept(),
      }
      code.set(String::new());
      error.set(String::new());
    }
  };
  let (reject, reject_key) = (agent.clone(), agent);
  let content = Column::new()
    .child(title(pixel::BLUETOOTH, "pairing"))
    .child(
      Text::new(move || question.get())
        .max_lines(3)
        .elide(Elide::End)
        .style(ink(TEXT).width(TEXT_W)),
    )
    .child(
      field(code, || false)
        .on_accept({
          let answer = answer.clone();
          move |cx, _| answer(cx)
        })
        .visible(asks_code),
    )
    .child(
      Text::new(move || error.get())
        .style(ink(PEACH))
        .visible(move || !error.with(String::is_empty)),
    )
    .child(
      Row::new()
        .gap(px(4))
        .justify(Justify::End)
        .style(Style::new().width(TEXT_W))
        .child(button("reject", false, move |_| reject.reject()).visible(move || !shows_code()))
        .child(button("ok", true, answer)),
    );
  dialog(output, content, move |_| reject_key.reject())
}
