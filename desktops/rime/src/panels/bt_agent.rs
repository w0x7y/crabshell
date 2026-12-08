//! Native Bluetooth pairing agent modal (handles BlueZ `org.bluez.Agent1`
//! requests from anywhere — Control Center, `bluetoothctl`, or incoming phone
//! pairings). Uses separate unblurred scrim+shadow (`rime-catcher`) and
//! card-sized blurred glass (`rime-panel`) surfaces, mapped only while active.

use std::rc::Rc;

use crabshell::prelude::*;

use super::polkit::action_button;
use crate::components::{
  ShadowLook, boxed, glyph, label, panel_shadow, screen_size, surface, text_style,
};
use crate::theme::{self, Theme};

const WIDTH: u32 = 360;

#[derive(Clone, Copy)]
struct BtAgentState {
  code: Signal<String>,
  error: Signal<String>,
  target_output: Memo<Option<String>>,
}

/// Initializes shared pairing dialog state once in the root closure.
pub fn provide(cx: &Cx) {
  let agent = cx.bluetooth_agent();
  let request = agent.request();
  let target_output = cx.focused_output();
  let state = BtAgentState {
    code: cx.signal(String::new()),
    error: cx.signal(String::new()),
    target_output,
  };
  cx.provide(state);

  cx.effect(move || {
    request.get();
    state.code.set(String::new());
    state.error.set(String::new());
  });
}

/// Maps the Bluetooth pairing modal on `output` only while a pairing request is pending.
pub fn bt_agent(cx: &Cx, output: &Output) {
  let agent = cx.bluetooth_agent();
  let request = agent.request();
  let polkit_req = cx.polkit_agent().request();
  let state = *cx
    .service::<BtAgentState>()
    .expect("the root closure provides the Bluetooth agent state");
  let out_name = output.name();
  // Polkit takes precedence if both overlap, so two Exclusive overlays never stack.
  let active = cx.memo(move || {
    request.with(Option::is_some)
      && polkit_req.with(Option::is_none)
      && state
        .target_output
        .with(|t| t.as_deref().is_none_or(|n| n == out_name))
  });
  let card_rect = cx.signal(Rect::new(0.0, 0.0, WIDTH as f32, 220.0));

  let output = output.clone();
  cx.lazy_window(
    move || active.get(),
    move |cx| {
      vec![
        scrim_surface(cx, &output, card_rect),
        card_surface(cx, &output, agent.clone(), request, state, card_rect),
      ]
    },
  );
}

fn scrim_surface(cx: &Cx, output: &Output, card_rect: Signal<Rect>) -> PanelWindow {
  let t = Theme::get(cx);
  let size = screen_size(cx, output);
  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Bottom | Edge::Left | Edge::Right)
    .exclusive_zone(-1)
    .layer(Layer::Overlay)
    .namespace("rime-catcher")
    .keyboard_focus(KeyboardFocus::None)
    .child(
      Stack::new()
        .style(move || {
          Style::new()
            .width(size.get().0)
            .height(size.get().1)
            .background(t.pal.get().scrim)
        })
        .child(panel_shadow(
          t,
          move || {
            let (sw, sh) = size.get();
            let h = card_rect.get().height.max(1.0);
            Some(Rect::new(
              ((sw - WIDTH as f32) / 2.0).round(),
              ((sh - h) / 2.0).round(),
              WIDTH as f32,
              h,
            ))
          },
          ShadowLook {
            radius: theme::PANEL_RADIUS,
            blur: 32.0,
            offset_y: 10.0,
            dark_alpha: 0.55,
            light_alpha: 0.25,
          },
          || 1.0,
        )),
    )
}

fn card_surface(
  cx: &Cx,
  output: &Output,
  agent: BluetoothAgent,
  request: ReadSignal<Option<PairingRequest>>,
  state: BtAgentState,
  card_rect: Signal<Rect>,
) -> PanelWindow {
  let t = Theme::get(cx);
  let p = move || t.pal.get();
  let devices = cx.bluetooth().devices();

  let dev_name = cx.memo(move || {
    let path = request.with(|r| r.as_ref().map(|r| r.device.clone()).unwrap_or_default());
    devices.with(|all| {
      all
        .iter()
        .find(|d| d.path == path)
        .map(|d| d.name.clone())
        .unwrap_or(path)
    })
  });
  let needs_input = cx.memo(move || {
    request.with(|r| {
      matches!(
        r.as_ref().map(|r| &r.kind),
        Some(PairingKind::PinCode | PairingKind::Passkey)
      )
    })
  });
  let is_display_only = cx.memo(move || {
    request.with(|r| {
      matches!(
        r.as_ref().map(|r| &r.kind),
        Some(PairingKind::DisplayPinCode { .. } | PairingKind::DisplayPasskey { .. })
      )
    })
  });
  let subtitle = cx.memo(move || {
    let name = dev_name.get();
    request.with(|r| match r.as_ref().map(|r| &r.kind) {
      Some(PairingKind::Confirmation { passkey }) => {
        format!("Confirm passkey {passkey:06} matches {name}.")
      }
      Some(PairingKind::PinCode) => format!("Enter the PIN code for {name}."),
      Some(PairingKind::Passkey) => format!("Enter the 6-digit passkey shown on {name}."),
      Some(PairingKind::DisplayPinCode { pin_code }) => format!("Type PIN {pin_code} on {name}."),
      Some(PairingKind::DisplayPasskey { passkey, entered }) => {
        if *entered > 0 {
          format!("Type {passkey:06} on {name} ({entered}/6 digits entered).")
        } else {
          format!("Type {passkey:06} on {name} and press Enter.")
        }
      }
      Some(PairingKind::Authorization) => format!("Allow {name} to pair with this computer?"),
      Some(PairingKind::Service { uuid }) => format!("Allow {name} to use service {uuid}?"),
      _ => String::new(),
    })
  });

  let submit: Rc<dyn Fn()> = Rc::new({
    let agent = agent.clone();
    move || {
      let text = state.code.get_untracked();
      let trimmed = text.trim();
      match request.with_untracked(|r| r.as_ref().map(|r| r.kind.clone())) {
        Some(PairingKind::PinCode) => {
          let valid =
            (1..=16).contains(&trimmed.len()) && trimmed.bytes().all(|b| b.is_ascii_alphanumeric());
          if !valid {
            state
              .error
              .set("PIN must be 1 to 16 letters and digits.".into());
            return;
          }
          state.error.set(String::new());
          state.code.set(String::new());
          agent.answer_pin_code(trimmed);
        }
        Some(PairingKind::Passkey) => {
          let parsed = trimmed.parse::<u32>().ok().filter(|n| *n <= 999_999);
          let Some(n) = parsed else {
            state.error.set("Passkey must be 000000 to 999999.".into());
            return;
          };
          state.error.set(String::new());
          state.code.set(String::new());
          agent.answer_passkey(n);
        }
        _ => agent.accept(),
      }
    }
  });

  let cancel_key = agent.clone();
  let reject_btn = agent.clone();
  let dismiss_btn = agent.clone();
  let submit_enter = submit.clone();
  let submit_btn = submit.clone();

  let header = Row::new()
    .gap(14)
    .align(Align::Start)
    .child(
      Row::new()
        .align(Align::Center)
        .justify(Justify::Center)
        .style(move || {
          Style::new()
            .width(44.0)
            .height(44.0)
            .radius(12.0)
            .shrink(0.0)
            .background(p().accent_soft)
            .transition(t.canim())
        })
        .child(glyph(cx, 0xF00AF, 22.0, move || p().blue)),
    )
    .child(
      Column::new()
        .gap(4)
        .style(Style::new().grow(1.0).shrink(1.0).min_width(0.0))
        .child(boxed(
          22.0,
          label("Bluetooth pairing", move || {
            text_style(t, 16.0, p().fg_bright).font(theme::font(16.0).weight(theme::DEMI_BOLD))
          }),
        ))
        .child(
          Text::new(move || subtitle.get())
            .max_lines(3)
            .elide(Elide::End)
            .style(move || text_style(t, theme::FONT_SMALL, p().fg).line_height(1.35)),
        ),
    );

  let field = Row::new()
    .align(Align::Center)
    .visible(move || needs_input.get())
    .style(move || {
      let has_err = !state.error.with(String::is_empty);
      Style::new()
        .height(44.0)
        .padding(0, 14)
        .radius(10.0)
        .background(p().card)
        .border(1.5, if has_err { p().red } else { p().blue })
    })
    .child(
      TextInput::new(state.code)
        .placeholder("PIN or 6-digit passkey")
        .focus(move || needs_input.get())
        .selection_color(move || Some(p().blue.with_alpha(0.32)))
        .selected_text_color(move || Some(p().fg_bright))
        .on_accept(move |_, _| submit_enter())
        .style(move || {
          Style::new()
            .grow(1.0)
            .font(theme::font(theme::FONT_SIZE))
            .color(p().fg_bright)
            .clip(true)
        }),
    );

  let err_line = label(
    move || state.error.get(),
    move || text_style(t, theme::FONT_SMALL, p().red),
  )
  .visible(move || !state.error.with(String::is_empty));

  let actions = Row::new()
    .gap(10)
    .justify(Justify::End)
    .child(
      action_button(cx, "Dismiss", false, || true, move |_| dismiss_btn.accept())
        .visible(move || is_display_only.get()),
    )
    .child(
      action_button(cx, "Reject", false, || true, move |_| reject_btn.reject())
        .visible(move || !is_display_only.get()),
    )
    .child(
      action_button(cx, "Confirm", true, || true, move |_| submit_btn())
        .visible(move || !is_display_only.get()),
    );

  let card = Column::new()
    .gap(14)
    .geometry(card_rect)
    .style(move || {
      surface(t, true, true)
        .width(WIDTH as f32)
        .shrink(0.0)
        .radius(theme::PANEL_RADIUS)
        .padding(18, 20)
    })
    .child(header)
    .child(field)
    .child(err_line)
    .child(actions);

  PanelWindow::new(output)
    .exclusive_zone(-1)
    .layer(Layer::Overlay)
    .namespace("rime-panel")
    .width(WIDTH)
    .fit_content(true)
    .keyboard_focus(KeyboardFocus::Exclusive)
    .on_key(move |_, event| {
      if event.key == Key::Escape {
        if is_display_only.get_untracked() {
          cancel_key.accept();
        } else {
          cancel_key.reject();
        }
        return true;
      }
      false
    })
    .child(card)
}
