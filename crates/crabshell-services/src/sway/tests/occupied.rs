//! Which workspaces hold windows, against the fake Sway.

use super::*;
use crate::sway::ipc::GET_TREE;

const WINDOW_EVENT: u32 = 0x8000_0003;

/// A `GET_TREE` reply as Sway writes it, trimmed: on HEADLESS-1, `1` holds
/// a tiled window, `2` none, and `3` only a floating one; the scratchpad
/// holds one too.
const TREE: &str = r#"{"id":1,"type":"root","name":"root","nodes":[
  {"id":2,"type":"output","name":"__i3","nodes":[{"id":3,"type":"workspace","name":"__i3_scratch",
    "nodes":[],"floating_nodes":[{"id":9,"type":"floating_con","name":"hidden","nodes":[]}]}]},
  {"id":4,"type":"output","name":"HEADLESS-1","nodes":[
    {"id":5,"type":"workspace","name":"1","nodes":[{"id":10,"type":"con","name":"foot","nodes":[]}],
      "floating_nodes":[]},
    {"id":6,"type":"workspace","name":"2","nodes":[],"floating_nodes":[]},
    {"id":7,"type":"workspace","name":"3","nodes":[],
      "floating_nodes":[{"id":11,"type":"floating_con","name":"mpv","nodes":[]}]}]}]}"#;

fn window_event(change: &str) -> String {
  format!(r#"{{"change":"{change}","container":{{"id":10}}}}"#)
}

#[test]
fn occupied_workspaces_are_asked_for_on_first_use_and_after_a_window_comes_goes_or_moves() {
  let fake = FakeSway::new();
  let (mut shell, mut peer) = Harness::connect(&fake);
  let sway = shell.cx.sway();
  peer.read_nothing();

  let occupied = sway.occupied_workspaces();
  assert_eq!(peer.read(), (SUBSCRIBE, r#"["window"]"#.to_owned()));
  assert_eq!(peer.read(), (GET_TREE, String::new()));
  peer.send(SUBSCRIBE, r#"{"success":true}"#);
  peer.send(GET_TREE, TREE);
  shell.turn();
  assert_eq!(occupied.get_untracked(), ["1", "3"]);
  assert_eq!(
    shell.cx.child().sway().occupied_workspaces(),
    occupied,
    "one list"
  );

  // A title change, the commonest window event, asks for nothing.
  peer.send(WINDOW_EVENT, &window_event("title"));
  shell.turn();
  peer.read_nothing();
  for change in ["new", "close", "move"] {
    peer.send(WINDOW_EVENT, &window_event(change));
    shell.turn();
    assert_eq!(peer.read(), (GET_TREE, String::new()), "{change}");
  }
  peer.send(GET_TREE, r#"{"type":"root","nodes":[]}"#);
  shell.turn();
  assert_eq!(occupied.get_untracked(), Vec::<String>::new());

  // A bad tree is logged and the list kept.
  peer.send(WINDOW_EVENT, &window_event("new"));
  shell.turn();
  assert_eq!(peer.read(), (GET_TREE, String::new()));
  let logs = capture_logs(|| {
    peer.send(GET_TREE, r#"{"nodes": 5}"#);
    shell.turn();
  });
  assert!(logs.contains("a bad tree from Sway"), "{logs}");
  peer.read_nothing();
}

#[test]
fn a_bar_that_never_asks_never_hears_of_windows_and_one_that_asks_sleeps() {
  let fake = FakeSway::new();
  let (mut shell, mut peer) = Harness::connect(&fake);
  // Connected without the window subscription.
  peer.read_nothing();
  let _occupied = shell.cx.sway().occupied_workspaces();
  assert_eq!(peer.read(), (SUBSCRIBE, r#"["window"]"#.to_owned()));
  assert_eq!(peer.read(), (GET_TREE, String::new()));
  peer.send(SUBSCRIBE, r#"{"success":true}"#);
  peer.send(GET_TREE, TREE);
  shell.run_for(Duration::from_millis(50));
  // One wakeup: the one that ends the run.
  assert_eq!(shell.run_for(Duration::from_millis(500)), 1);
}
