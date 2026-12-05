//! Each window's app id, title, workspace and rectangle, against the
//! fake Sway.

use super::*;
use crate::sway::SwayWindow;
use crate::sway::ipc::GET_TREE;
use crabshell_ui::Rect;

const WINDOW_EVENT: u32 = 0x8000_0003;

/// A `GET_TREE` reply as Sway writes it, trimmed: `1` holds a tiled foot
/// in a split, `3` a floating X11 mpv, and the scratchpad a third window.
const TREE: &str = r#"{"id":1,"type":"root","name":"root","rect":{"x":0,"y":0,"width":1920,"height":1080},"nodes":[
  {"id":2,"type":"output","name":"__i3","nodes":[{"id":3,"type":"workspace","name":"__i3_scratch",
    "nodes":[],"floating_nodes":[{"id":9,"type":"floating_con","name":"notes","app_id":"notes","shell":"xdg_shell",
      "rect":{"x":10,"y":20,"width":300,"height":200},"window_rect":{"x":0,"y":0,"width":300,"height":200},"nodes":[]}]}]},
  {"id":4,"type":"output","name":"HEADLESS-1","nodes":[
    {"id":5,"type":"workspace","name":"1","nodes":[{"id":12,"type":"con","name":null,"layout":"splith","nodes":[
      {"id":10,"type":"con","name":"~/src","app_id":"foot","shell":"xdg_shell","pid":7,
        "rect":{"x":0,"y":0,"width":960,"height":1080},"window_rect":{"x":2,"y":2,"width":956,"height":1076},"nodes":[]}]}],
      "floating_nodes":[]},
    {"id":7,"type":"workspace","name":"3","nodes":[],
      "floating_nodes":[{"id":11,"type":"floating_con","name":"film.mkv","app_id":null,"shell":"xwayland",
        "window_properties":{"class":"mpv"},
        "rect":{"x":100,"y":50,"width":640,"height":400},"window_rect":{"x":0,"y":24,"width":640,"height":376},"nodes":[]}]}]}]}"#;

fn window(id: i64, app_id: &str, title: &str, workspace: &str, rect: Rect) -> SwayWindow {
  SwayWindow {
    id,
    app_id: app_id.to_owned(),
    title: title.to_owned(),
    workspace: workspace.to_owned(),
    rect,
  }
}

fn event(change: &str) -> String {
  format!(r#"{{"change":"{change}","container":{{"id":10}}}}"#)
}

#[test]
fn windows_are_asked_for_on_first_use_and_after_each_change_that_moves_or_renames_one() {
  let fake = FakeSway::new();
  let (mut shell, mut peer) = Harness::connect(&fake);
  let sway = shell.cx.sway();
  peer.read_nothing();

  let windows = sway.windows();
  assert_eq!(peer.read(), (SUBSCRIBE, r#"["window"]"#.to_owned()));
  assert_eq!(peer.read(), (GET_TREE, String::new()));
  peer.send(SUBSCRIBE, r#"{"success":true}"#);
  peer.send(GET_TREE, TREE);
  shell.turn();
  assert_eq!(
    windows.get_untracked(),
    [
      window(
        9,
        "notes",
        "notes",
        "__i3_scratch",
        Rect::new(10.0, 20.0, 300.0, 200.0)
      ),
      window(10, "foot", "~/src", "1", Rect::new(2.0, 2.0, 956.0, 1076.0)),
      window(
        11,
        "mpv",
        "film.mkv",
        "3",
        Rect::new(100.0, 74.0, 640.0, 376.0)
      ),
    ]
  );
  assert_eq!(shell.cx.child().sway().windows(), windows, "one list");

  for change in [
    "new",
    "close",
    "move",
    "title",
    "fullscreen_mode",
    "floating",
  ] {
    peer.send(WINDOW_EVENT, &event(change));
    shell.turn();
    assert_eq!(peer.read(), (GET_TREE, String::new()), "{change}");
  }
  // Focus, urgency and marks move nothing.
  for change in ["focus", "urgent", "mark"] {
    peer.send(WINDOW_EVENT, &event(change));
    shell.turn();
    peer.read_nothing();
  }
  // A renamed or moved workspace renames or moves its windows.
  for change in ["rename", "move"] {
    peer.send(WORKSPACE_EVENT, &event(change));
    shell.turn();
    assert_eq!(peer.read().0, GET_WORKSPACES, "{change}");
    assert_eq!(peer.read(), (GET_TREE, String::new()), "{change}");
  }
  peer.send(WORKSPACE_EVENT, &event("focus"));
  shell.turn();
  assert_eq!(peer.read().0, GET_WORKSPACES);
  peer.read_nothing();
}

#[test]
fn a_closed_socket_empties_the_windows() {
  let fake = FakeSway::new();
  let (mut shell, mut peer) = Harness::connect(&fake);
  let windows = shell.cx.sway().windows();
  assert_eq!(peer.read(), (SUBSCRIBE, r#"["window"]"#.to_owned()));
  assert_eq!(peer.read(), (GET_TREE, String::new()));
  peer.send(SUBSCRIBE, r#"{"success":true}"#);
  peer.send(GET_TREE, TREE);
  shell.turn();
  assert_eq!(windows.get_untracked().len(), 3);
  drop(peer);
  shell.turn();
  assert_eq!(windows.get_untracked(), []);
}

#[test]
fn a_config_that_reads_windows_sleeps_while_sway_is_silent() {
  let fake = FakeSway::new();
  let (mut shell, mut peer) = Harness::connect(&fake);
  peer.read_nothing();
  let _windows = shell.cx.sway().windows();
  assert_eq!(peer.read(), (SUBSCRIBE, r#"["window"]"#.to_owned()));
  assert_eq!(peer.read(), (GET_TREE, String::new()));
  peer.send(SUBSCRIBE, r#"{"success":true}"#);
  peer.send(GET_TREE, TREE);
  shell.run_for(Duration::from_millis(50));
  // One wakeup: the one that ends the run.
  assert_eq!(shell.run_for(Duration::from_millis(500)), 1);
}
