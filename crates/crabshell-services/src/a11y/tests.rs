use std::cell::RefCell;
use std::future::poll_fn;
use std::pin::Pin;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crabshell_reactive::{Runtime, Signal};
use crabshell_ui::{
  Accessibility, Button, Column, Key, KeyEvent, Modifiers, Output, PanelWindow, Row, Size, Slider,
  Text, TextInput, TextSystem, Window,
};
use serde::de::DeserializeOwned;
use zbus::export::futures_core::Stream;
use zbus::{Connection, ObjectPath, OwnedObjectPath, Variant};

use super::{A11Y_BUS, A11Y_PATH, REGISTRY, ROOT, STATUS, follow_accessibility};
use crate::Config;
use crate::testing::{FakeService, Harness, PrivateBus, capture_logs, offline, reply, watch_logs};

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const TEXT: &str = "org.a11y.atspi.Text";
const EDITABLE_TEXT: &str = "org.a11y.atspi.EditableText";
const VALUE: &str = "org.a11y.atspi.Value";
const PEER: &str = "org.freedesktop.DBus.Peer";
const DESKTOP: &str = "/org/a11y/atspi/accessible/root";

fn online(bus: &PrivateBus) -> Config {
  Config {
    session_bus: Some(bus.address.parse().expect("dbus-daemon's address")),
    ..offline()
  }
}

/// The launcher, saying `enabled` and naming `bus` as the accessibility
/// bus too, and the registry, which keeps each plug it embeds.
struct Fakes {
  launcher: FakeService,
  registry: FakeService,
  plugs: Rc<RefCell<Vec<(String, OwnedObjectPath)>>>,
}

fn fakes(shell: &mut Harness, bus: &PrivateBus, enabled: bool) -> Fakes {
  let launcher = FakeService::start(shell, bus, A11Y_BUS);
  launcher.add(
    A11Y_PATH,
    STATUS,
    &[
      ("IsEnabled", Variant::from(enabled)),
      ("ScreenReaderEnabled", Variant::from(false)),
    ],
  );
  let address = bus.address.clone();
  launcher.on("GetAddress", move |call| reply(call, &address));
  launcher.own(shell);
  let registry = FakeService::start(shell, bus, REGISTRY);
  let plugs = Rc::new(RefCell::new(Vec::new()));
  let kept = Rc::clone(&plugs);
  registry.on("Embed", move |call| {
    let plug = call
      .body()
      .deserialize::<(String, OwnedObjectPath)>()
      .ok()?;
    kept.borrow_mut().push(plug);
    let desktop = (REGISTRY, ObjectPath::from_static_str_unchecked(DESKTOP));
    reply(call, &(desktop,))
  });
  registry.own(shell);
  Fakes {
    launcher,
    registry,
    plugs,
  }
}

/// The counter bar: a button counting its clicks into `count`.
fn counter(shell: &Harness, count: Signal<u32>) -> Window {
  let panel = PanelWindow::new(&Output::new("DP-1")).child(
    Row::new()
      .child(
        Button::new(Text::new(move || format!("clicked {} times", count.get())))
          .on_click(move |_| count.update(|n| *n += 1)),
      )
      .child(Text::new("hello")),
  );
  let window = Window::new(&shell.cx, panel);
  window.set_size(Size::new(300.0, 30.0));
  lay_out(&window);
  window
}

fn lay_out(window: &Window) {
  Runtime::current().flush();
  window.layout(&mut TextSystem::new());
}

/// A shell with the registry, its counter bar, and the fakes.
fn shell(bus: &PrivateBus, enabled: bool) -> (Harness, Fakes, Window, Signal<u32>) {
  let mut shell = Harness::new(online(bus));
  shell.cx.provide(Accessibility::default());
  let fakes = fakes(&mut shell, bus, enabled);
  let count = shell.cx.signal(0);
  let window = counter(&shell, count);
  follow_accessibility(&shell.cx);
  (shell, fakes, window, count)
}

/// Waits for the shell to embed, and returns its bus name.
fn embedded(shell: &mut Harness, fakes: &Fakes) -> String {
  let plugs = Rc::clone(&fakes.plugs);
  shell.retry_until("the embed", || !plugs.borrow().is_empty(), |_| {});
  let (name, path) = fakes.plugs.borrow()[0].clone();
  assert_eq!(path.as_str(), ROOT);
  name
}

/// A screen reader's call to `member` on the shell's object `path`.
fn call<R: DeserializeOwned + zbus::Type + 'static>(
  shell: &mut Harness,
  client: &Connection,
  (name, path): (&str, &str),
  (interface, member): (&str, &str),
  body: impl serde::Serialize + zbus::DynamicType + 'static,
) -> zbus::Result<R> {
  let (client, name, path) = (client.clone(), name.to_owned(), path.to_owned());
  let (interface, member) = (interface.to_owned(), member.to_owned());
  shell.block_on(async move {
    let reply = client
      .call_method(
        Some(name.as_str()),
        path.as_str(),
        Some(interface.as_str()),
        member.as_str(),
        &body,
      )
      .await?;
    reply.body().deserialize::<R>()
  })
}

fn children(shell: &mut Harness, client: &Connection, at: (&str, &str)) -> Vec<String> {
  let children: Vec<(String, OwnedObjectPath)> =
    call(shell, client, at, (ACCESSIBLE, "GetChildren"), ()).expect("the children");
  children
    .into_iter()
    .map(|(_, path)| path.to_string())
    .collect()
}

fn name_of(shell: &mut Harness, client: &Connection, at: (&str, &str)) -> String {
  let value: zbus::OwnedVariant = call(
    shell,
    client,
    at,
    (crate::dbus::PROPERTIES, "Get"),
    (ACCESSIBLE, "Name"),
  )
  .expect("the name");
  String::try_from(value).expect("a string")
}

/// The counter bar's button, found from the application root as a
/// screen reader walks to it.
fn find_button(shell: &mut Harness, client: &Connection, name: &str) -> String {
  let windows = children(shell, client, (name, ROOT));
  assert_eq!(windows.len(), 1, "one window");
  let row = children(shell, client, (name, &windows[0]));
  let items = children(shell, client, (name, &row[0]));
  assert_eq!(items.len(), 2, "the button and the text");
  items[0].clone()
}

#[test]
fn a_screen_reader_reads_the_counter_bar_and_clicks_its_button() {
  let bus = PrivateBus::start();
  let (mut shell, fakes, window, count) = shell(&bus, true);
  let name = embedded(&mut shell, &fakes);
  let client = shell.block_on(bus.connect(&[]));
  let windows = children(&mut shell, &client, (&name, ROOT));
  let role = |shell: &mut Harness, path: &str| -> u32 {
    call(shell, &client, (&name, path), (ACCESSIBLE, "GetRole"), ()).expect("a role")
  };
  assert_eq!(role(&mut shell, ROOT), 75, "the application");
  assert_eq!(role(&mut shell, &windows[0]), 23, "a frame");
  let button = find_button(&mut shell, &client, &name);
  assert_eq!(role(&mut shell, &button), 43, "a push button");
  assert_eq!(
    name_of(&mut shell, &client, (&name, &button)),
    "clicked 0 times"
  );
  let states: Vec<u32> = call(
    &mut shell,
    &client,
    (&name, &button),
    (ACCESSIBLE, "GetState"),
    (),
  )
  .expect("states");
  // Focusable, enabled, sensitive, showing and visible.
  assert_eq!(states, [1 << 8 | 1 << 11 | 1 << 24 | 1 << 25 | 1 << 30, 0]);
  let interfaces: Vec<String> = call(
    &mut shell,
    &client,
    (&name, &button),
    (ACCESSIBLE, "GetInterfaces"),
    (),
  )
  .expect("interfaces");
  assert!(
    interfaces
      .iter()
      .any(|interface| interface == "org.a11y.atspi.Action")
  );
  assert!(
    !interfaces.iter().any(|i| i == TEXT || i == VALUE),
    "{interfaces:?}"
  );
  let ((x, y, width, height),): ((i32, i32, i32, i32),) = call(
    &mut shell,
    &client,
    (&name, &button),
    ("org.a11y.atspi.Component", "GetExtents"),
    (1u32,),
  )
  .expect("extents");
  assert_eq!((x, y), (0, 0));
  assert!(width > 0 && height == 30, "{width}x{height}");
  // The registry is the application's parent, and the application the
  // window's.
  let parent = |shell: &mut Harness, path: &str| -> (String, String) {
    let value: zbus::OwnedVariant = call(
      shell,
      &client,
      (&name, path),
      (crate::dbus::PROPERTIES, "Get"),
      (ACCESSIBLE, "Parent"),
    )
    .expect("the parent");
    let (bus, path): (String, OwnedObjectPath) = value.try_into().expect("a reference");
    (bus, path.to_string())
  };
  assert_eq!(
    parent(&mut shell, ROOT),
    (REGISTRY.to_owned(), DESKTOP.to_owned())
  );
  assert_eq!(
    parent(&mut shell, &windows[0]),
    (name.clone(), ROOT.to_owned())
  );

  let clicked: bool = call(
    &mut shell,
    &client,
    (&name, &button),
    ("org.a11y.atspi.Action", "DoAction"),
    (0i32,),
  )
  .expect("the click");
  assert!(clicked);
  assert_eq!(count.get_untracked(), 1);
  lay_out(&window);
  assert_eq!(
    name_of(&mut shell, &client, (&name, &button)),
    "clicked 1 times"
  );
  let gone = call::<u32>(
    &mut shell,
    &client,
    (&name, "/org/a11y/atspi/accessible/7_7"),
    (ACCESSIBLE, "GetRole"),
    (),
  );
  assert!(gone.is_err(), "no such object");
  // at-spi2-registryd pings each application on `/` when a client
  // leaves, and drops one that answers with an error.
  let ping = (&*name, "/");
  let pinged = call::<()>(&mut shell, &client, ping, (PEER, "Ping"), ());
  assert!(pinged.is_ok(), "the ping is answered: {pinged:?}");
  drop(fakes.registry);
}

/// Collects the accessibility events the shell broadcasts, as
/// `member path detail detail1`.
fn listen(shell: &mut Harness, bus: &PrivateBus) -> Rc<RefCell<Vec<String>>> {
  let client = shell.block_on(bus.connect(&[]));
  let rule = "type='signal',interface='org.a11y.atspi.Event.Object'";
  let added = shell.block_on({
    let client = client.clone();
    async move { crate::dbus::bus_call(&client, "AddMatch", rule).await }
  });
  added.expect("the match");
  let heard = Rc::new(RefCell::new(Vec::new()));
  let kept = Rc::clone(&heard);
  let mut messages = zbus::MessageStream::from(&client);
  shell.spawn(async move {
    while let Some(Ok(message)) = poll_fn(|cx| Pin::new(&mut messages).poll_next(cx)).await {
      let header = message.header();
      let Some(member) = header.member().map(|member| member.to_string()) else {
        continue;
      };
      let path = header.path().map_or(String::new(), |path| path.to_string());
      if let Ok((detail, one, two, data, _)) = message.body().deserialize::<(
        String,
        i32,
        i32,
        zbus::OwnedVariant,
        std::collections::HashMap<String, zbus::OwnedVariant>,
      )>() {
        let short = format!("{member} {path} {detail} {one}");
        // And with detail2 and the data, as `TextChanged … insert 5 1 "x"`.
        let long = format!("{short} {two} {}", *data);
        kept.borrow_mut().extend([short, long]);
      }
    }
  });
  heard
}

#[test]
fn tab_and_a_new_label_are_heard_by_a_screen_reader() {
  let bus = PrivateBus::start();
  let (mut shell, fakes, window, count) = shell(&bus, true);
  let name = embedded(&mut shell, &fakes);
  let heard = listen(&mut shell, &bus);
  let client = shell.block_on(bus.connect(&[]));
  let button = find_button(&mut shell, &client, &name);
  window.keyboard_enter();
  window.key(&KeyEvent {
    key: Key::Tab,
    text: None,
    modifiers: Modifiers::default(),
    repeat: false,
  });
  let focused = format!("StateChanged {button} focused 1");
  let seen = Rc::clone(&heard);
  shell.retry_until(
    "the focus event",
    || seen.borrow().contains(&focused),
    |_| {},
  );
  count.set(5);
  lay_out(&window);
  let renamed = format!("PropertyChange {button} accessible-name 0");
  let seen = Rc::clone(&heard);
  shell.retry_until(
    "the name event",
    || seen.borrow().contains(&renamed),
    |_| {},
  );
}

#[test]
fn with_the_status_off_nothing_joins_until_it_turns_on_and_back() {
  let bus = PrivateBus::start();
  let (mut shell, fakes, _window, _count) = shell(&bus, false);
  // The status's read, whose reply can land after a quiet moment.
  let service = shell.cx.service::<super::Service>().expect("the service");
  shell.wait_until("the status read", || {
    let status = service.status.borrow();
    status
      .as_ref()
      .is_some_and(|status| !status.props.borrow().is_empty())
  });
  shell.settle();
  // Idle: the status read, nothing asked of the launcher or registry.
  let wakeups = shell.run_until(Instant::now() + Duration::from_millis(400));
  assert_eq!(wakeups, 1, "woke while the status said no");
  assert!(fakes.plugs.borrow().is_empty());
  assert!(
    !fakes
      .launcher
      .calls
      .borrow()
      .iter()
      .any(|call| call.starts_with("GetAddress")),
    "asked for the accessibility bus"
  );

  fakes.launcher.set(
    &mut shell,
    A11Y_PATH,
    STATUS,
    &[("ScreenReaderEnabled", Variant::from(true))],
  );
  let name = embedded(&mut shell, &fakes);
  // Still on, so served as it was.
  fakes.launcher.set(
    &mut shell,
    A11Y_PATH,
    STATUS,
    &[("IsEnabled", Variant::from(true))],
  );
  shell.settle();
  assert_eq!(fakes.plugs.borrow().len(), 1, "embedded again");
  let stopped = "no screen reader listens now";
  watch_logs(|logs| {
    fakes.launcher.set(
      &mut shell,
      A11Y_PATH,
      STATUS,
      &[
        ("IsEnabled", Variant::from(false)),
        ("ScreenReaderEnabled", Variant::from(false)),
      ],
    );
    shell.wait_until("the stop", || logs().contains(stopped));
  });
  shell.settle();
  // Its connection to the accessibility bus is gone with its name.
  let client = shell.block_on(bus.connect(&[]));
  let role = call::<u32>(
    &mut shell,
    &client,
    (&name, ROOT),
    (ACCESSIBLE, "GetRole"),
    (),
  );
  assert!(role.is_err(), "still served");
  let wakeups = shell.run_until(Instant::now() + Duration::from_millis(400));
  assert_eq!(wakeups, 1, "woke after it stopped");
}

#[test]
fn a_panicking_click_is_logged_and_the_shell_still_answers() {
  let bus = PrivateBus::start();
  let mut shell = Harness::new(online(&bus));
  shell.cx.provide(Accessibility::default());
  let fakes = fakes(&mut shell, &bus, true);
  let panel = PanelWindow::new(&Output::new("DP-1"))
    .child(Row::new().child(Button::new(Text::new("boom")).on_click(|_| panic!("clicked badly"))));
  let window = Window::new(&shell.cx, panel);
  window.set_size(Size::new(300.0, 30.0));
  lay_out(&window);
  follow_accessibility(&shell.cx);
  let name = embedded(&mut shell, &fakes);
  let client = shell.block_on(bus.connect(&[]));
  let windows = children(&mut shell, &client, (&name, ROOT));
  let row = children(&mut shell, &client, (&name, &windows[0]));
  let button = children(&mut shell, &client, (&name, &row[0]))[0].clone();
  let logs = capture_logs(|| {
    let clicked: bool = call(
      &mut shell,
      &client,
      (&name, &button),
      ("org.a11y.atspi.Action", "DoAction"),
      (0i32,),
    )
    .expect("an answer");
    assert!(clicked);
  });
  assert!(
    logs.contains(
      "handler PanelWindow[DP-1]/Row/Button[0].on_click panicked and is disabled: clicked badly"
    ),
    "{logs}"
  );
  assert_eq!(name_of(&mut shell, &client, (&name, &button)), "boom");
}

#[test]
fn what_a_screen_reader_caches_by_is_announced() {
  let bus = PrivateBus::start();
  let mut shell = Harness::new(online(&bus));
  shell.cx.provide(Accessibility::default());
  let fakes = fakes(&mut shell, &bus, true);
  let (on, shown) = (shell.cx.signal(true), shell.cx.signal(true));
  let items = shell.cx.signal(vec![1]);
  let panel = PanelWindow::new(&Output::new("DP-1")).child(
    Row::new()
      .child(
        Button::new(Text::new("mute"))
          .enabled(move || on.get())
          .visible(move || shown.get()),
      )
      .children_keyed(
        move || items.get(),
        |n| *n,
        |_, n| Text::new(move || n.get().to_string()),
      ),
  );
  let window = Window::new(&shell.cx, panel);
  window.set_size(Size::new(300.0, 30.0));
  lay_out(&window);
  follow_accessibility(&shell.cx);
  let name = embedded(&mut shell, &fakes);
  let heard = listen(&mut shell, &bus);
  let client = shell.block_on(bus.connect(&[]));
  let windows = children(&mut shell, &client, (&name, ROOT));
  let row = children(&mut shell, &client, (&name, &windows[0]))[0].clone();
  let button = children(&mut shell, &client, (&name, &row))[0].clone();
  let wait = |shell: &mut Harness, what: String| {
    let seen = Rc::clone(&heard);
    shell.retry_until(&what.clone(), move || seen.borrow().contains(&what), |_| {});
  };
  on.set(false);
  lay_out(&window);
  wait(&mut shell, format!("StateChanged {button} enabled 0"));
  wait(&mut shell, format!("StateChanged {button} sensitive 0"));
  shown.set(false);
  lay_out(&window);
  wait(&mut shell, format!("StateChanged {button} showing 0"));
  wait(&mut shell, format!("StateChanged {button} visible 0"));
  items.set(vec![1, 2]);
  lay_out(&window);
  wait(&mut shell, format!("ChildrenChanged {row} add 2"));
  // A second window opens, then closes.
  let other = counter(&shell, shell.cx.signal(0));
  wait(&mut shell, format!("ChildrenChanged {ROOT} add 1"));
  drop(other);
  wait(&mut shell, format!("ChildrenChanged {ROOT} remove 1"));
}

#[test]
fn while_locked_a_panel_button_is_unknown_and_never_clicked() {
  let bus = PrivateBus::start();
  let (mut shell, fakes, _window, count) = shell(&bus, true);
  let name = embedded(&mut shell, &fakes);
  let client = shell.block_on(bus.connect(&[]));
  let button = find_button(&mut shell, &client, &name);
  let lock = crabshell_ui::Lock::new(
    &shell.cx,
    crabshell_ui::SessionLock::new().surface(|_, _| Text::new("locked")),
  );
  let surface = lock.surface(&Output::new("DP-1")).expect("the lock lives");
  surface.set_size(Size::new(300.0, 30.0));
  lay_out(&surface);
  let clicked = call::<bool>(
    &mut shell,
    &client,
    (&name, &button),
    ("org.a11y.atspi.Action", "DoAction"),
    (0i32,),
  );
  assert!(clicked.is_err(), "the button behind the lock answered");
  assert_eq!(count.get_untracked(), 0);
  let windows = children(&mut shell, &client, (&name, ROOT));
  assert_eq!(windows.len(), 1);
  assert_eq!(name_of(&mut shell, &client, (&name, &windows[0])), "");
  let surface_children = children(&mut shell, &client, (&name, &windows[0]));
  assert_eq!(
    name_of(&mut shell, &client, (&name, &surface_children[0])),
    "locked"
  );
}

#[test]
fn a_refused_embed_is_tried_again_at_the_next_word_from_the_status() {
  let bus = PrivateBus::start();
  let mut shell = Harness::new(online(&bus));
  shell.cx.provide(Accessibility::default());
  let fakes = fakes(&mut shell, &bus, false);
  // The registry leaves before the screen reader comes, so Embed fails.
  let Fakes {
    launcher,
    registry,
    plugs,
  } = fakes;
  registry.leave(&mut shell);
  let _window = counter(&shell, shell.cx.signal(0));
  follow_accessibility(&shell.cx);
  shell.settle();
  let on = [("IsEnabled", Variant::from(true))];
  watch_logs(|logs| {
    launcher.set(&mut shell, A11Y_PATH, STATUS, &on);
    let refused = "the accessibility registry refused the shell";
    shell.wait_until("the refusal", || logs().contains(refused));
  });
  assert!(plugs.borrow().is_empty());
  let registry = FakeService::start(&mut shell, &bus, REGISTRY);
  let kept = Rc::clone(&plugs);
  registry.on("Embed", move |call| {
    kept.borrow_mut().push(call.body().deserialize().ok()?);
    let desktop = (REGISTRY, ObjectPath::from_static_str_unchecked(DESKTOP));
    reply(call, &(desktop,))
  });
  registry.own(&mut shell);
  launcher.set(&mut shell, A11Y_PATH, STATUS, &on);
  let seen = Rc::clone(&plugs);
  shell.retry_until("the second embed", || !seen.borrow().is_empty(), |_| {});
}

#[test]
fn no_at_bridge_follows_nothing_and_at_spi_bus_address_skips_the_launcher() {
  let bus = PrivateBus::start();
  let mut shell = Harness::new(Config {
    no_at_bridge: true,
    ..online(&bus)
  });
  shell.cx.provide(Accessibility::default());
  let opted_out = fakes(&mut shell, &bus, true);
  let _window = counter(&shell, shell.cx.signal(0));
  let logs = capture_logs(|| {
    follow_accessibility(&shell.cx);
    shell.settle();
  });
  assert!(logs.contains("NO_AT_BRIDGE=1"), "{logs}");
  assert!(
    opted_out.plugs.borrow().is_empty(),
    "embedded with NO_AT_BRIDGE=1"
  );
  drop((shell, opted_out));

  let mut shell = Harness::new(Config {
    at_spi_bus: Some(bus.address.clone()),
    ..online(&bus)
  });
  shell.cx.provide(Accessibility::default());
  let given = fakes(&mut shell, &bus, true);
  let _window = counter(&shell, shell.cx.signal(0));
  follow_accessibility(&shell.cx);
  embedded(&mut shell, &given);
  let asked = given.launcher.calls.borrow().clone();
  assert!(
    !asked.iter().any(|call| call.starts_with("GetAddress")),
    "{asked:?}"
  );
}

/// A shell with the registry, before its window is made.
fn registered(bus: &PrivateBus) -> (Harness, Fakes) {
  let mut shell = Harness::new(online(bus));
  shell.cx.provide(Accessibility::default());
  let fakes = fakes(&mut shell, bus, true);
  (shell, fakes)
}

/// Serves a window holding `column` to a screen reader, and returns the
/// window, the shell's bus name and the column's widgets' paths.
fn served(
  shell: &mut Harness,
  fakes: &Fakes,
  bus: &PrivateBus,
  column: Column,
) -> (Window, String, Vec<String>) {
  let window = Window::new(
    &shell.cx,
    PanelWindow::new(&Output::new("DP-1")).child(column),
  );
  window.set_size(Size::new(300.0, 200.0));
  lay_out(&window);
  follow_accessibility(&shell.cx);
  let name = embedded(shell, fakes);
  let client = shell.block_on(bus.connect(&[]));
  let windows = children(shell, &client, (&name, ROOT));
  let column = children(shell, &client, (&name, &windows[0]))[0].clone();
  let widgets = children(shell, &client, (&name, &column));
  (window, name, widgets)
}

fn property<T: TryFrom<zbus::OwnedVariant>>(
  shell: &mut Harness,
  client: &Connection,
  at: (&str, &str),
  (interface, name): (&str, &str),
) -> T {
  let body = (interface.to_owned(), name.to_owned());
  let value: zbus::OwnedVariant =
    call(shell, client, at, (crate::dbus::PROPERTIES, "Get"), body).expect("the property");
  T::try_from(value).unwrap_or_else(|_| panic!("{name} of the wrong type"))
}

#[test]
fn a_screen_reader_reads_a_field_and_a_password_gives_nothing_away() {
  let bus = PrivateBus::start();
  let (mut shell, fakes) = registered(&bus);
  let column = Column::new()
    .child(TextInput::new(shell.cx.signal("hello wörld".to_owned())))
    .child(TextInput::new(shell.cx.signal("s3cret".to_owned())).password(true));
  let (_window, name, widgets) = served(&mut shell, &fakes, &bus, column);
  let client = shell.block_on(bus.connect(&[]));
  let (field, password) = (
    (name.as_str(), widgets[0].as_str()),
    (name.as_str(), widgets[1].as_str()),
  );
  let interfaces: Vec<String> = call(
    &mut shell,
    &client,
    field,
    (ACCESSIBLE, "GetInterfaces"),
    (),
  )
  .expect("interfaces");
  assert!(interfaces.iter().any(|i| i == TEXT), "{interfaces:?}");
  assert!(!interfaces.iter().any(|i| i == VALUE), "{interfaces:?}");
  let count: i32 = property(&mut shell, &client, field, (TEXT, "CharacterCount"));
  let caret: i32 = property(&mut shell, &client, field, (TEXT, "CaretOffset"));
  assert_eq!((count, caret), (11, 11));
  let text = |shell: &mut Harness, at: (&str, &str), member: &str, body: (i32, i32)| -> String {
    call(shell, &client, at, (TEXT, member), body).expect("the text")
  };
  assert_eq!(text(&mut shell, field, "GetText", (0, -1)), "hello wörld");
  assert_eq!(text(&mut shell, field, "GetText", (6, 8)), "wö");
  let char: i32 = call(
    &mut shell,
    &client,
    field,
    (TEXT, "GetCharacterAtOffset"),
    (7i32,),
  )
  .expect("a character");
  assert_eq!(char, 'ö' as i32);
  let word: (String, i32, i32) = call(
    &mut shell,
    &client,
    field,
    (TEXT, "GetStringAtOffset"),
    (8i32, 1u32),
  )
  .expect("a word");
  assert_eq!(word, ("wörld".to_owned(), 6, 11));

  let role: u32 = call(&mut shell, &client, password, (ACCESSIBLE, "GetRole"), ()).expect("a role");
  assert_eq!(role, 40, "password text");
  assert_eq!(text(&mut shell, password, "GetText", (0, -1)), "••••••");
  let line: (String, i32, i32) = call(
    &mut shell,
    &client,
    password,
    (TEXT, "GetStringAtOffset"),
    (0i32, 3u32),
  )
  .expect("a line");
  assert_eq!(line, ("••••••".to_owned(), 0, 6));
  let char: i32 = call(
    &mut shell,
    &client,
    password,
    (TEXT, "GetCharacterAtOffset"),
    (0i32,),
  )
  .expect("a character");
  assert_eq!(char, '•' as i32);
  let count: i32 = property(&mut shell, &client, password, (TEXT, "CharacterCount"));
  assert_eq!(count, 6);
}

#[test]
fn a_screen_reader_reads_and_moves_a_slider_unless_it_is_off() {
  let bus = PrivateBus::start();
  let (mut shell, fakes) = registered(&bus);
  let (value, on) = (shell.cx.signal(4.0f32), shell.cx.signal(true));
  let column = Column::new().child(
    Slider::new(value)
      .range(0.0, 10.0)
      .step(2.0)
      .enabled(move || on.get()),
  );
  let (window, name, widgets) = served(&mut shell, &fakes, &bus, column);
  let client = shell.block_on(bus.connect(&[]));
  let slider = (name.as_str(), widgets[0].as_str());
  let interfaces: Vec<String> = call(
    &mut shell,
    &client,
    slider,
    (ACCESSIBLE, "GetInterfaces"),
    (),
  )
  .expect("interfaces");
  assert!(interfaces.iter().any(|i| i == VALUE), "{interfaces:?}");
  assert!(!interfaces.iter().any(|i| i == TEXT), "{interfaces:?}");
  let all: std::collections::HashMap<String, zbus::OwnedVariant> = call(
    &mut shell,
    &client,
    slider,
    (crate::dbus::PROPERTIES, "GetAll"),
    (VALUE,),
  )
  .expect("the value");
  let number = |name: &str| f64::try_from(&*all[name]).expect("a double");
  assert_eq!(
    [
      number("MinimumValue"),
      number("MaximumValue"),
      number("CurrentValue"),
      number("MinimumIncrement")
    ],
    [0.0, 10.0, 4.0, 2.0]
  );
  let set = |shell: &mut Harness, to: f64| -> zbus::Result<()> {
    call(
      shell,
      &client,
      slider,
      (crate::dbus::PROPERTIES, "Set"),
      (VALUE, "CurrentValue", Variant::from(to)),
    )
  };
  set(&mut shell, 7.3).expect("the write");
  assert_eq!(value.get_untracked(), 8.0, "on a step");
  set(&mut shell, -3.0).expect("the write");
  assert_eq!(value.get_untracked(), 0.0, "within the range");
  let current: f64 = property(&mut shell, &client, slider, (VALUE, "CurrentValue"));
  assert_eq!(current, 0.0);
  on.set(false);
  lay_out(&window);
  let refused = set(&mut shell, 6.0);
  assert!(refused.is_err(), "a slider that is off moved");
  assert_eq!(value.get_untracked(), 0.0);
}

#[test]
fn typing_moving_the_caret_and_a_slider_are_heard() {
  let bus = PrivateBus::start();
  let (mut shell, fakes) = registered(&bus);
  let value = shell.cx.signal(0.5f32);
  let column = Column::new()
    .child(TextInput::new(shell.cx.signal("hi".to_owned())))
    .child(TextInput::new(shell.cx.signal(String::new())).password(true))
    .child(Slider::new(value));
  let (window, _name, widgets) = served(&mut shell, &fakes, &bus, column);
  let heard = listen(&mut shell, &bus);
  let wait = |shell: &mut Harness, what: String| {
    let seen = Rc::clone(&heard);
    shell.retry_until(&what.clone(), move || seen.borrow().contains(&what), |_| {});
  };
  let key = |key: Key, text: Option<&str>| KeyEvent {
    key,
    text: text.map(str::to_owned),
    modifiers: Modifiers::default(),
    repeat: false,
  };
  let field = &widgets[0];
  window.keyboard_enter();
  window.key(&key(Key::Tab, None));
  window.key(&key(Key::Character('x'), Some("x")));
  wait(&mut shell, format!("TextChanged {field} insert 2 1 \"x\""));
  wait(&mut shell, format!("TextCaretMoved {field}  3"));
  window.key(&key(Key::Backspace, None));
  wait(&mut shell, format!("TextChanged {field} delete 2 1 \"x\""));
  window.key(&key(Key::Home, None));
  wait(&mut shell, format!("TextCaretMoved {field}  0"));
  let password = &widgets[1];
  window.key(&key(Key::Tab, None));
  window.key(&key(Key::Character('z'), Some("z")));
  wait(
    &mut shell,
    format!("TextChanged {password} insert 0 1 \"•\""),
  );
  value.set(0.25);
  lay_out(&window);
  wait(
    &mut shell,
    format!("PropertyChange {} accessible-value 0 0 0.25", widgets[2]),
  );
  assert!(
    !heard.borrow().iter().any(|line| line.contains("\"z\"")),
    "the password's letter was heard"
  );
}

#[test]
fn a_screen_reader_reads_text_bounds_hits_points_and_moves_selection() {
  let bus = PrivateBus::start();
  let (mut shell, fakes) = registered(&bus);
  let column = Column::new()
    .style(
      crabshell_ui::Style::default()
        .padding_top(20)
        .padding_left(10),
    )
    .child(TextInput::new(shell.cx.signal("hello world".to_owned())))
    .child(TextInput::new(shell.cx.signal("s3cret".to_owned())).password(true));
  let (window, name, widgets) = served(&mut shell, &fakes, &bus, column);
  let client = shell.block_on(bus.connect(&[]));
  let field = (name.as_str(), widgets[0].as_str());
  let password = (name.as_str(), widgets[1].as_str());

  let (x0, y0, w0, h0): (i32, i32, i32, i32) = call(
    &mut shell,
    &client,
    field,
    (TEXT, "GetCharacterExtents"),
    (0i32, 1u32),
  )
  .expect("char 0 extents");
  let (x6, y6, w6, h6): (i32, i32, i32, i32) = call(
    &mut shell,
    &client,
    field,
    (TEXT, "GetCharacterExtents"),
    (6i32, 1u32),
  )
  .expect("char 6 extents");
  assert!(w0 > 0 && h0 > 0, "char 0 box: {x0},{y0} {w0}x{h0}");
  assert!(
    x6 > x0 && y6 == y0 && w6 > 0 && h6 == h0,
    "char 6 right of char 0"
  );

  // Out-of-range and negative offsets return an empty rectangle.
  let oob: (i32, i32, i32, i32) = call(
    &mut shell,
    &client,
    field,
    (TEXT, "GetCharacterExtents"),
    (99i32, 1u32),
  )
  .expect("oob extents");
  assert_eq!(oob, (0, 0, 0, 0));
  let neg: (i32, i32, i32, i32) = call(
    &mut shell,
    &client,
    field,
    (TEXT, "GetCharacterExtents"),
    (-1i32, 1u32),
  )
  .expect("neg extents");
  assert_eq!(neg, (0, 0, 0, 0));

  // Range extents cover the first word and full text with end = -1.
  let (rx, ry, rw, rh): (i32, i32, i32, i32) = call(
    &mut shell,
    &client,
    field,
    (TEXT, "GetRangeExtents"),
    (0i32, 5i32, 1u32),
  )
  .expect("range extents");
  assert_eq!((rx, ry, rh), (x0, y0, h0));
  assert!(rw > w0 && rx + rw <= x6, "word width {rw}");
  let (_, _, full_w, _): (i32, i32, i32, i32) = call(
    &mut shell,
    &client,
    field,
    (TEXT, "GetRangeExtents"),
    (0i32, -1i32, 1u32),
  )
  .expect("full range extents");
  assert!(full_w > rw, "full text wider than first word");

  // Hit-testing center of char 0 and char 6 returns those offsets; outside returns -1.
  let hit0: i32 = call(
    &mut shell,
    &client,
    field,
    (TEXT, "GetOffsetAtPoint"),
    (x0 + w0 / 2, y0 + h0 / 2, 1u32),
  )
  .expect("hit 0");
  assert_eq!(hit0, 0);
  let hit6: i32 = call(
    &mut shell,
    &client,
    field,
    (TEXT, "GetOffsetAtPoint"),
    (x6 + w6 / 2, y6 + h6 / 2, 1u32),
  )
  .expect("hit 6");
  assert_eq!(hit6, 6);
  let miss: i32 = call(
    &mut shell,
    &client,
    field,
    (TEXT, "GetOffsetAtPoint"),
    (290i32, 190i32, 1u32),
  )
  .expect("miss");
  assert_eq!(miss, -1);

  // Password field reports valid dot bounds and never leaks text.
  let (_, _, pw, ph): (i32, i32, i32, i32) = call(
    &mut shell,
    &client,
    password,
    (TEXT, "GetCharacterExtents"),
    (2i32, 1u32),
  )
  .expect("password dot extents");
  assert!(pw > 0 && ph > 0);

  // Caret and selection manipulation via Text interface.
  let moved: bool = call(
    &mut shell,
    &client,
    field,
    (TEXT, "SetCaretOffset"),
    (4i32,),
  )
  .expect("set caret");
  assert!(moved);
  let caret: i32 = property(&mut shell, &client, field, (TEXT, "CaretOffset"));
  assert_eq!(caret, 4);
  let bad_caret: bool = call(
    &mut shell,
    &client,
    field,
    (TEXT, "SetCaretOffset"),
    (99i32,),
  )
  .expect("oob caret");
  assert!(!bad_caret);

  let added: bool = call(
    &mut shell,
    &client,
    field,
    (TEXT, "AddSelection"),
    (0i32, 5i32),
  )
  .expect("add selection");
  assert!(added);
  let sel: (i32, i32) =
    call(&mut shell, &client, field, (TEXT, "GetSelection"), (0i32,)).expect("get selection");
  assert_eq!(sel, (0, 5));

  let updated: bool = call(
    &mut shell,
    &client,
    field,
    (TEXT, "SetSelection"),
    (0i32, 6i32, -1i32),
  )
  .expect("set selection");
  assert!(updated);
  let sel: (i32, i32) = call(&mut shell, &client, field, (TEXT, "GetSelection"), (0i32,))
    .expect("get updated selection");
  assert_eq!(sel, (6, 11));

  let wrong_idx: bool = call(
    &mut shell,
    &client,
    field,
    (TEXT, "RemoveSelection"),
    (1i32,),
  )
  .expect("wrong selection");
  assert!(!wrong_idx);
  let removed: bool = call(
    &mut shell,
    &client,
    field,
    (TEXT, "RemoveSelection"),
    (0i32,),
  )
  .expect("remove selection");
  assert!(removed);
  let n_sel: i32 =
    call(&mut shell, &client, field, (TEXT, "GetNSelections"), ()).expect("n selections");
  assert_eq!(n_sel, 0);
  drop(window);
}

#[test]
fn editable_text_edits_fields_and_respects_read_only() {
  let bus = PrivateBus::start();
  let (mut shell, fakes) = registered(&bus);
  let text = shell.cx.signal("hello".to_owned());
  let readonly = shell.cx.signal("fixed".to_owned());
  let secret = shell.cx.signal("pw".to_owned());
  let column = Column::new()
    .child(TextInput::new(text))
    .child(TextInput::new(readonly).read_only(true))
    .child(TextInput::new(secret).password(true));
  let (window, name, widgets) = served(&mut shell, &fakes, &bus, column);
  let heard = listen(&mut shell, &bus);
  let client = shell.block_on(bus.connect(&[]));
  let field = (name.as_str(), widgets[0].as_str());
  let ro = (name.as_str(), widgets[1].as_str());
  let password = (name.as_str(), widgets[2].as_str());

  let ifaces: Vec<String> = call(
    &mut shell,
    &client,
    field,
    (ACCESSIBLE, "GetInterfaces"),
    (),
  )
  .expect("field ifaces");
  assert!(ifaces.iter().any(|i| i == EDITABLE_TEXT), "{ifaces:?}");
  let ro_ifaces: Vec<String> =
    call(&mut shell, &client, ro, (ACCESSIBLE, "GetInterfaces"), ()).expect("ro ifaces");
  assert!(
    !ro_ifaces.iter().any(|i| i == EDITABLE_TEXT),
    "{ro_ifaces:?}"
  );

  // Insert with explicit char length, then delete, then replace all contents.
  let ok: bool = call(
    &mut shell,
    &client,
    field,
    (EDITABLE_TEXT, "InsertText"),
    (5i32, " world!", 6i32),
  )
  .expect("insert text");
  assert!(ok);
  assert_eq!(text.get_untracked(), "hello world");

  let deleted: bool = call(
    &mut shell,
    &client,
    field,
    (EDITABLE_TEXT, "DeleteText"),
    (5i32, 11i32),
  )
  .expect("delete text");
  assert!(deleted);
  assert_eq!(text.get_untracked(), "hello");

  let replaced: bool = call(
    &mut shell,
    &client,
    field,
    (EDITABLE_TEXT, "SetTextContents"),
    ("crabshell",),
  )
  .expect("set text contents");
  assert!(replaced);
  assert_eq!(text.get_untracked(), "crabshell");
  lay_out(&window);

  // Invalid offsets return false and leave the text untouched.
  let bad_ins: bool = call(
    &mut shell,
    &client,
    field,
    (EDITABLE_TEXT, "InsertText"),
    (99i32, "x", -1i32),
  )
  .expect("oob insert");
  assert!(!bad_ins);
  let bad_del: bool = call(
    &mut shell,
    &client,
    field,
    (EDITABLE_TEXT, "DeleteText"),
    (5i32, 2i32),
  )
  .expect("inverted delete");
  assert!(!bad_del);
  assert_eq!(text.get_untracked(), "crabshell");

  // Clipboard operations are refused cleanly without crashing.
  call::<()>(
    &mut shell,
    &client,
    field,
    (EDITABLE_TEXT, "CopyText"),
    (0i32, 4i32),
  )
  .expect("copy text");
  let cut: bool = call(
    &mut shell,
    &client,
    field,
    (EDITABLE_TEXT, "CutText"),
    (0i32, 4i32),
  )
  .expect("cut text");
  let paste: bool = call(
    &mut shell,
    &client,
    field,
    (EDITABLE_TEXT, "PasteText"),
    (0i32,),
  )
  .expect("paste text");
  assert!(!cut && !paste);

  // Read-only field refuses EditableText.
  let refused = call::<bool>(
    &mut shell,
    &client,
    ro,
    (EDITABLE_TEXT, "SetTextContents"),
    ("nope",),
  );
  assert!(refused.is_err(), "read-only field accepted EditableText");
  assert_eq!(readonly.get_untracked(), "fixed");

  // Password field accepts SetTextContents and emits only dots.
  let pw_ok: bool = call(
    &mut shell,
    &client,
    password,
    (EDITABLE_TEXT, "SetTextContents"),
    ("topsecret",),
  )
  .expect("set password");
  assert!(pw_ok);
  assert_eq!(secret.get_untracked(), "topsecret");
  let seen = Rc::clone(&heard);
  let expected = format!("TextChanged {} insert 2 7 \"•••••••\"", widgets[2]);
  shell.retry_until(
    "password dots event",
    move || seen.borrow().contains(&expected),
    |_| {},
  );
  assert!(
    !heard.borrow().iter().any(|line| line.contains("topsecret")),
    "password leaked in AT-SPI event"
  );
}
