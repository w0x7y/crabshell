//! `cx.window_switcher()`'s model without a compositor: the snapshot, the
//! pick, accept and cancel, the IPC commands and Alt's release.

use crabshell_reactive::{Runtime, Signal};
use crabshell_ui::{Cx, Key, KeyEvent, Modifiers};
use crabshell_wayland::Toplevel;

use crate::shell::Toplevels;
use crate::switcher::WindowSwitcher;

fn toplevel(id: u64) -> Toplevel {
  Toplevel {
    id,
    title: format!("window {id}"),
    app_id: String::from("app"),
    outputs: Vec::new(),
    activated: false,
    maximized: false,
    minimized: false,
    fullscreen: false,
    parent: None,
    hyprland_address: None,
    workspace: None,
    rect: None,
    hidden: false,
  }
}

/// A switcher over windows `ids`, focused in the order `recent` gives.
struct Fixture {
  cx: Cx,
  list: Signal<Vec<Toplevel>>,
  recent: Signal<Vec<u64>>,
  switcher: WindowSwitcher,
}

fn fixture(ids: &[u64], recent: &[u64]) -> Fixture {
  let cx = Cx::new(Runtime::current().new_owner());
  let list = cx.signal(ids.iter().copied().map(toplevel).collect::<Vec<_>>());
  let recent = cx.signal(recent.to_vec());
  let toplevels = Toplevels::detached(list.read_only(), recent.read_only());
  let switcher = WindowSwitcher::new(&cx, toplevels);
  Runtime::current().flush();
  Fixture {
    cx,
    list,
    recent,
    switcher,
  }
}

/// The ids the switcher shows, in order.
fn shown(switcher: WindowSwitcher) -> Vec<u64> {
  let windows = switcher.windows().get_untracked();
  windows.iter().map(|window| window.id).collect()
}

fn picked(switcher: WindowSwitcher) -> Option<u64> {
  switcher.picked().get_untracked()
}

fn open(switcher: WindowSwitcher) -> bool {
  switcher.open().get_untracked()
}

fn release(key: Key) -> KeyEvent {
  KeyEvent {
    key,
    text: None,
    modifiers: Modifiers::default(),
    repeat: false,
  }
}

#[test]
fn step_opens_on_the_window_before_cycles_and_accept_focuses_the_pick() {
  let runtime = Runtime::current();
  let f = fixture(&[1, 2, 3], &[2, 3, 1]);
  let sw = f.switcher;
  assert!(!open(sw));
  sw.step(1);
  runtime.flush();
  assert!(open(sw));
  assert_eq!(shown(sw), [2, 3, 1], "most recently focused first");
  assert_eq!(picked(sw), Some(3), "the window before the focused one");
  // The order is a snapshot: a focus change while open moves nothing.
  f.recent.set(vec![1, 2, 3]);
  runtime.flush();
  assert_eq!(shown(sw), [2, 3, 1]);
  sw.step(1);
  assert_eq!(picked(sw), Some(1));
  sw.step(1);
  assert_eq!(picked(sw), Some(2), "it wraps around");
  sw.step(-1);
  assert_eq!(picked(sw), Some(1));
  assert_eq!(sw.accept(), Some(1));
  runtime.flush();
  assert!(!open(sw));
  assert_eq!(sw.accept(), None, "closed, accept does nothing");
  // Opened again, it takes the order anew.
  sw.step(1);
  runtime.flush();
  assert_eq!(shown(sw), [1, 2, 3]);
  f.cx.owner().dispose();
}

#[test]
fn stepping_back_opens_on_the_oldest_and_two_steps_in_one_turn_both_count() {
  let runtime = Runtime::current();
  let f = fixture(&[1, 2, 3], &[2, 3, 1]);
  let sw = f.switcher;
  sw.step(-1);
  assert_eq!(picked(sw), Some(1), "the least recently focused");
  sw.cancel();
  runtime.flush();
  assert!(!open(sw));
  // Two Alt+Tabs before a flush: the second steps on from the first.
  sw.step(1);
  sw.step(1);
  runtime.flush();
  assert_eq!(picked(sw), Some(1));
  f.cx.owner().dispose();
}

#[test]
fn opened_from_outside_it_takes_the_order_and_picks_the_window_before() {
  let runtime = Runtime::current();
  let f = fixture(&[1, 2], &[2, 1]);
  let sw = f.switcher;
  sw.open().set(true);
  runtime.flush();
  assert_eq!(shown(sw), [2, 1]);
  assert_eq!(picked(sw), Some(1));
  // Escape on a popover writes false: closed with no focus.
  sw.open().set(false);
  runtime.flush();
  f.recent.set(vec![1, 2]);
  sw.open().set(true);
  runtime.flush();
  assert_eq!(shown(sw), [1, 2], "taken anew at each opening");
  f.cx.owner().dispose();
}

#[test]
fn one_window_is_picked_and_none_never_opens() {
  let runtime = Runtime::current();
  let f = fixture(&[7], &[7]);
  f.switcher.step(1);
  runtime.flush();
  assert_eq!(picked(f.switcher), Some(7));
  f.cx.owner().dispose();

  let f = fixture(&[], &[]);
  f.switcher.step(1);
  runtime.flush();
  assert!(!open(f.switcher));
  f.switcher.open().set(true);
  runtime.flush();
  assert!(!open(f.switcher), "nothing to switch to");
  f.cx.owner().dispose();
}

#[test]
fn a_window_that_closes_leaves_and_the_pick_moves_on() {
  let runtime = Runtime::current();
  let f = fixture(&[1, 2, 3, 4], &[1, 2, 3, 4]);
  let sw = f.switcher;
  sw.step(2);
  runtime.flush();
  assert_eq!(picked(sw), Some(3));
  // A title change shows; the order stays.
  f.list
    .update(|list| list[0].title = String::from("renamed"));
  runtime.flush();
  assert_eq!(sw.windows().get_untracked()[0].title, "renamed");
  f.list.update(|list| list.retain(|window| window.id != 3));
  runtime.flush();
  assert_eq!(shown(sw), [1, 2, 4]);
  assert_eq!(picked(sw), Some(4), "the next one in the order");
  f.list.update(|list| list.retain(|window| window.id != 4));
  runtime.flush();
  assert_eq!(picked(sw), Some(2), "the last when none follows");
  f.list.set(Vec::new());
  runtime.flush();
  assert!(!open(sw), "every window gone closes it");
  f.cx.owner().dispose();
}

#[test]
fn ipc_commands_and_alts_release_drive_it() {
  let runtime = Runtime::current();
  let f = fixture(&[1, 2, 3], &[1, 2, 3]);
  let sw = f.switcher;
  let run = |function: &str| sw.command(function).expect("a known command");
  run("toggle");
  runtime.flush();
  assert_eq!((open(sw), picked(sw)), (true, Some(2)));
  run("next");
  run("prev");
  run("prev");
  assert_eq!(picked(sw), Some(1));
  run("toggle");
  runtime.flush();
  assert!(!open(sw), "toggle closes an open one");
  run("prev");
  runtime.flush();
  assert_eq!(picked(sw), Some(3));
  run("close");
  runtime.flush();
  assert!(!open(sw));
  run("accept");
  assert!(!open(sw), "accept opens nothing");
  assert!(sw.command("other").is_err());

  run("next");
  runtime.flush();
  sw.key_released(&release(Key::Tab));
  assert!(open(sw), "only Alt accepts");
  sw.key_released(&release(Key::Alt));
  runtime.flush();
  assert!(!open(sw));
  f.cx.owner().dispose();
}

fn press(key: Key, shift: bool) -> KeyEvent {
  KeyEvent {
    modifiers: Modifiers {
      shift,
      ..Modifiers::default()
    },
    ..release(key)
  }
}

#[test]
fn key_steps_accepts_and_cancels_only_while_open() {
  let runtime = Runtime::current();
  let f = fixture(&[1, 2, 3], &[1, 2, 3]);
  let sw = f.switcher;
  let key = |key: Key, shift: bool| sw.key(&press(key, shift));
  assert!(!key(Key::Tab, false), "closed, it takes no key");
  assert!(!key(Key::Escape, false));
  assert!(!open(sw), "a key never opens it");
  sw.step(1);
  runtime.flush();
  assert_eq!(picked(sw), Some(2));
  assert!(key(Key::Tab, false));
  assert_eq!(picked(sw), Some(3));
  assert!(key(Key::Tab, true), "Shift+Tab steps back");
  assert_eq!(picked(sw), Some(2));
  for (arrow, to) in [
    (Key::Right, 3),
    (Key::Left, 2),
    (Key::Down, 3),
    (Key::Up, 2),
  ] {
    assert!(key(arrow.clone(), false));
    assert_eq!(picked(sw), Some(to), "{arrow:?}");
  }
  assert!(!key(Key::Character('a'), false), "other keys go on");
  assert!(!key(Key::Alt, false));
  assert!(key(Key::Enter, false));
  runtime.flush();
  assert!(!open(sw), "Enter accepts");
  sw.step(1);
  runtime.flush();
  assert!(key(Key::Escape, false));
  runtime.flush();
  assert!(!open(sw), "Escape cancels");
  f.cx.owner().dispose();
}

#[test]
fn its_nodes_go_with_its_context() {
  let runtime = Runtime::current();
  runtime.flush();
  let nodes = runtime.node_count();
  let f = fixture(&[1, 2], &[2, 1]);
  f.switcher.step(1);
  runtime.flush();
  f.cx.owner().dispose();
  runtime.flush();
  assert_eq!(runtime.node_count(), nodes);
}
