//! The polkit agent's "Authenticate" dialog and the Bluetooth pairing dialog. Each
//! exists only while its request waits, in the middle of the focused monitor.

use crabshell::prelude::*;

use crate::theme::{self, BIG, UI};
use crate::{Ui, frame, icons};

const TEXT_W: f32 = 320.0;

pub fn setup(cx: &Cx, ui: Ui) {
  let polkit = cx.polkit_agent().request();
  let pairing = cx.bluetooth_agent();
  // Answer pairings the devices or bluetoothctl start too, not only our own.
  pairing.make_default();
  let pairing = pairing.request();
  let focused = cx.focused_output();
  cx.per_output(move |cx, output| {
    let name = output.name();
    let here = move || focused.with(|f| f.as_deref().is_none_or(|f| f == name));
    let (a, b) = (output.clone(), output.clone());
    let here2 = here.clone();
    cx.lazy_window(
      move || polkit.with(Option::is_some) && here(),
      move |cx| authenticate(cx, &a, ui),
    );
    cx.lazy_window(
      move || pairing.with(Option::is_some) && here2(),
      move |cx| pair(cx, &b, ui),
    );
    Vec::new()
  });
}

/// A dialog in the middle of `output` that holds the keyboard; Escape runs `cancel`.
fn window(
  output: &Output,
  ui: Ui,
  icon: &'static str,
  title: &'static str,
  body: impl Widget,
  cancel: impl Fn(&Cx) + 'static,
) -> PanelWindow {
  PanelWindow::new(output)
    .layer(Layer::Overlay)
    .fit_content(true)
    .keyboard_focus(KeyboardFocus::Exclusive)
    .namespace("retroism-95-dialog")
    .on_key(move |cx, event| {
      let escape = event.key == Key::Escape;
      if escape {
        cancel(cx);
      }
      escape
    })
    .style(move || Style::new().font(UI).color(ui.pal().text))
    .child(frame::panel(
      ui,
      frame::title_bar(icon, title, ui, Row::new()),
      body,
    ))
}

fn wrapped(text: impl IntoProp<String>) -> Text {
  Text::new(text)
    .max_lines(6)
    .elide(Elide::End)
    .style(Style::new().width(TEXT_W))
}

fn authenticate(cx: &Cx, output: &Output, ui: Ui) -> PanelWindow {
  let pal = move || ui.pal();
  let agent = cx.polkit_agent();
  let request = agent.request();
  let answer = cx.signal(String::new());
  let field =
    |f: fn(&AuthRequest) -> String| move || request.with(|r| r.as_ref().map(f).unwrap_or_default());
  let busy = move || {
    request.with(|r| {
      r.as_ref()
        .is_some_and(|r| matches!(r.state, AuthState::Busy | AuthState::Waiting))
    })
  };
  let prompt = field(|r| match &r.state {
    AuthState::Asking { message, .. } => message.trim().to_string(),
    _ => "Password:".into(),
  });
  let shown = move || {
    request.with(|r| {
      matches!(
        r.as_ref().map(|r| &r.state),
        Some(AuthState::Asking { visible: true, .. })
      )
    })
  };
  let problem = field(|r| match &r.state {
    AuthState::Failed { message } => message.clone(),
    _ => r
      .errors
      .last()
      .or(r.info.last())
      .cloned()
      .unwrap_or_default(),
  });
  let send = {
    let agent = agent.clone();
    move || {
      if !busy() {
        agent.respond(answer.get_untracked());
        answer.set(String::new());
      }
    }
  };
  let send2 = send.clone();
  let identities = Column::new().align(Align::Start).children_keyed(
    move || request.with(|r| r.as_ref().map(|r| r.identities.clone()).unwrap_or_default()),
    |name| name.clone(),
    move |_, name| {
      let user = name.get_untracked();
      let on = {
        let user = user.clone();
        move || request.with(|r| r.as_ref().and_then(|r| r.identities.first()) == Some(&user))
      };
      let pick = pick_identity(user.clone());
      Button::new(
        Row::new()
          .gap(6)
          .align(Align::Center)
          .child(icons::icon_dyn(
            move || if on() { "radio-on" } else { "radio-off" },
            1,
          ))
          .child(Text::new(user)),
      )
      .cursor(CursorShape::Default)
      .on_click(pick)
    },
  );
  let cancel = {
    let agent = agent.clone();
    move |_: &Cx| agent.cancel()
  };
  let cancel2 = cancel.clone();
  let form = Column::new()
    .gap(8)
    .child(wrapped(field(|r| r.message.clone())))
    .child(
      wrapped(field(|r| r.action_id.clone()))
        .style(move || Style::new().width(TEXT_W).color(pal().muted)),
    )
    .child(identities)
    .child(
      Row::new()
        .gap(8)
        .align(Align::Center)
        .child(Text::new(prompt))
        .child(theme::field(
          pal,
          TextInput::new(answer)
            .password(move || !shown())
            .max_length(Some(256))
            .read_only(busy)
            .focus(true)
            .on_accept(move |_, _| send()),
          200.0,
        )),
    )
    .child(
      wrapped(problem)
        .style(Style::new().width(TEXT_W).color(Color::hex("#c00000")))
        .visible(move || !problem().is_empty()),
    )
    .child(
      Row::new()
        .gap(6)
        .justify(Justify::End)
        .child(
          theme::button(cx, pal, "OK", true)
            .enabled(move || !busy())
            .on_click(move |_| send2()),
        )
        .child(theme::button(cx, pal, "Cancel", false).on_click(cancel)),
    );
  let body = Row::new()
    .gap(14)
    .padding(14, 14)
    .align(Align::Start)
    .child(icons::icon("key", 2))
    .child(form);
  window(output, ui, "key", "Authenticate", body, cancel2)
}

/// Puts `user` first among the request's identities.
fn pick_identity(user: String) -> impl Fn(&Cx) + 'static {
  move |cx: &Cx| cx.polkit_agent().pick_identity(&user)
}

/// What a pairing request asks, the code to show or type, and whether it is a yes or no.
fn question(kind: &PairingKind, device: &str) -> (String, Option<String>, bool) {
  match kind {
    PairingKind::PinCode => (format!("Type the PIN code for {device}."), None, false),
    PairingKind::Passkey => (format!("Type the passkey {device} shows."), None, false),
    PairingKind::DisplayPinCode { pin_code } => (
      format!("Type this PIN code on {device}, then press Enter there."),
      Some(pin_code.clone()),
      false,
    ),
    PairingKind::DisplayPasskey { passkey, entered } => (
      format!("Type this passkey on {device}. {entered} of 6 digits typed."),
      Some(format!("{passkey:06}")),
      false,
    ),
    PairingKind::Confirmation { passkey } => (
      format!("Does {device} show this passkey?"),
      Some(format!("{passkey:06}")),
      true,
    ),
    PairingKind::Authorization => (format!("Let {device} pair with this computer?"), None, true),
    PairingKind::Service { uuid } => (format!("Let {device} use the service {uuid}?"), None, true),
    _ => (format!("Let {device} pair with this computer?"), None, true),
  }
}

fn pair(cx: &Cx, output: &Output, ui: Ui) -> PanelWindow {
  let pal = move || ui.pal();
  let agent = cx.bluetooth_agent();
  let request = agent.request();
  let devices = cx.bluetooth().devices();
  let asked = cx.memo(move || {
    request.with(|r| {
      r.as_ref().map(|r| {
        let device = devices.with(|all| {
          all
            .iter()
            .find(|d| d.path == r.device)
            .map_or("the device".to_string(), |d| d.name.clone())
        });
        (r.kind.clone(), question(&r.kind, &device))
      })
    })
  });
  let typed = cx.signal(String::new());
  let needs_input = move || {
    asked.with(|a| {
      matches!(
        a.as_ref().map(|a| &a.0),
        Some(PairingKind::PinCode | PairingKind::Passkey)
      )
    })
  };
  let yes_no = move || asked.with(|a| a.as_ref().is_some_and(|a| a.1.2));
  let ok = {
    let agent = agent.clone();
    move || match asked.with_untracked(|a| a.as_ref().map(|a| a.0.clone())) {
      Some(PairingKind::PinCode) => agent.answer_pin_code(&typed.get_untracked()),
      Some(PairingKind::Passkey) => {
        if let Ok(passkey) = typed.get_untracked().trim().parse() {
          agent.answer_passkey(passkey);
        }
      }
      Some(_) => agent.accept(),
      None => {}
    }
  };
  let ok2 = ok.clone();
  let reject = {
    let agent = agent.clone();
    move |_: &Cx| agent.reject()
  };
  let form = Column::new()
    .gap(10)
    .child(wrapped(move || {
      asked.with(|a| a.as_ref().map(|a| a.1.0.clone()).unwrap_or_default())
    }))
    .child(
      Text::new(move || asked.with(|a| a.as_ref().and_then(|a| a.1.1.clone()).unwrap_or_default()))
        .style(Style::new().font(BIG))
        .visible(move || asked.with(|a| a.as_ref().is_some_and(|a| a.1.1.is_some()))),
    )
    .child(
      theme::field(
        pal,
        TextInput::new(typed)
          .max_length(Some(16))
          .focus(true)
          .on_accept(move |_, _| ok()),
        200.0,
      )
      .visible(needs_input),
    )
    .child(
      Row::new()
        .gap(6)
        .justify(Justify::End)
        .child(
          theme::button(
            cx,
            pal,
            move || if yes_no() { "Yes" } else { "OK" }.to_string(),
            true,
          )
          .on_click(move |_| ok2()),
        )
        .child(
          theme::button(
            cx,
            pal,
            move || if yes_no() { "No" } else { "Cancel" }.to_string(),
            false,
          )
          .on_click(reject.clone()),
        ),
    );
  let body = Row::new()
    .gap(14)
    .padding(14, 14)
    .align(Align::Start)
    .child(icons::icon("bluetooth", 2))
    .child(form);
  window(output, ui, "bluetooth", "Bluetooth Pairing", body, reject)
}
