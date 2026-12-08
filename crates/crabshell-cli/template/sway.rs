use crabshell::prelude::*;

const BAR: Style = Style::new()
    .background(Color::rgb(0x1e, 0x1e, 0x2e))
    .color(Color::rgb(0xcd, 0xd6, 0xf4))
    .font(Font::new("Inter", 13.0));
const WS: Style = Style::new().padding(2, 8).radius(4.0);
const WS_FOCUSED: Style = WS.background(Color::rgb(0x45, 0x47, 0x5a));
const TILE: Style = WS.width(160.0);
const TILE_PICKED: Style = WS_FOCUSED.width(160.0);

fn main() {
    // A key that works anywhere is bound in the compositor's config to
    // `crabshell ipc <target> <function>`, which calls a `cx.ipc` handler.
    // The window switcher wants these in ~/.config/sway/config:
    //   bindsym Mod1+Tab exec crabshell ipc switcher next
    //   bindsym Mod1+Shift+Tab exec crabshell ipc switcher prev
    crabshell::run(|cx| {
        cx.per_output(bar);
        switcher(cx);
    });
}

/// Alt+Tab: the windows in focus order; letting go of Alt focuses the pick.
fn switcher(cx: &Cx) {
    let switcher = cx.window_switcher();
    cx.popover(switcher.open(), Reveal::pop(), move |_cx, output| {
        PanelWindow::new(output)
            .fit_content(true)
            .style(BAR)
            .on_key(move |_cx, key| switcher.key(key))
            .child(Row::new().gap(4).padding(8, 8).children_keyed(
                move || switcher.windows().get(),
                |w| w.id,
                move |_cx, w| {
                    let id = w.get_untracked().id;
                    Button::new(Text::new(move || w.get().title).ellipsis(true))
                        .style(move || if switcher.picked().get() == Some(id) { TILE_PICKED } else { TILE })
                        .on_click(move |_| {
                            switcher.picked().set(Some(id));
                            switcher.accept();
                        })
                },
            ))
    });
}

fn bar(cx: &Cx, output: &Output) -> PanelWindow {
    let clock = cx.clock(Precision::Minute);
    let workspaces = cx.sway().workspaces();
    let sink = cx.audio().default_sink();
    let output_name = output.name();

    PanelWindow::new(output)
        .anchors(Edge::Top | Edge::Left | Edge::Right)
        .height(30)
        .exclusive_zone(30)
        .style(BAR)
        .child(
            Row::new()
                .gap(8)
                .padding(4, 8)
                .child(Row::new().gap(4).children_keyed(
                    move || {
                        workspaces.get().into_iter()
                            .filter(|w| w.output == output_name)
                            .collect::<Vec<_>>()
                    },
                    |w| w.id,
                    |_cx, ws| {
                        Button::new(Text::new(move || ws.get().name))
                            .style(move || if ws.get().focused { WS_FOCUSED } else { WS })
                            .on_click(move |cx| cx.sway().focus_workspace(&ws.get().name))
                    },
                ))
                .child(Spacer::new())
                .child(Tray::new().icon_size(18))
                .child(
                    Button::new(Text::new(move || match sink.get() {
                        Some(s) if s.muted => "muted".to_string(),
                        Some(s) => format!("vol {}%", s.volume_percent),
                        None => "no audio".to_string(),
                    }))
                    .on_click(|cx| cx.audio().toggle_mute())
                    .on_scroll(|cx, steps| cx.audio().change_volume(steps * 5)),
                )
                .child(Text::new(move || clock.get().strftime("%a %d %b  %H:%M").to_string())),
        )
}
