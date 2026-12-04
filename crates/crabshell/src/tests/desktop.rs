//! `cx.desktop_visible`'s rule: nothing covers, no idle, no lock.

use std::cell::Cell;
use std::rc::Rc;

use crabshell_reactive::Runtime;
use crabshell_ui::Cx;

use crate::desktop::visible;

#[test]
fn the_desktop_shows_only_while_nothing_covers_it_and_writes_only_changes() {
  let runtime = Runtime::current();
  let nodes = runtime.node_count();
  let cx = Cx::new(runtime.new_owner());
  let (covered, idle, locked) = (cx.signal(false), cx.signal(false), cx.signal(false));
  let shown = visible(
    &cx,
    Rc::new(move || covered.get()),
    idle.read_only(),
    locked.read_only(),
  );
  assert!(shown.get_untracked(), "true from the start");
  let writes = Rc::new(Cell::new(0));
  cx.effect({
    let writes = Rc::clone(&writes);
    move || {
      shown.get();
      writes.set(writes.get() + 1);
    }
  });
  runtime.flush();
  for signal in [covered, idle, locked] {
    signal.set(true);
    runtime.flush();
    assert!(!shown.get_untracked());
    signal.set(false);
    runtime.flush();
    assert!(shown.get_untracked());
  }
  assert_eq!(writes.get(), 7, "the first run and one per change");
  // Covered and locked at once, then only one cleared: still hidden, and
  // no write for a change that changes nothing.
  covered.set(true);
  locked.set(true);
  runtime.flush();
  locked.set(false);
  runtime.flush();
  assert!(!shown.get_untracked());
  assert_eq!(writes.get(), 8);
  cx.owner().dispose();
  assert_eq!(
    runtime.node_count(),
    nodes,
    "everything went with the context"
  );
}
