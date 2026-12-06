//! Pixel-art icons, one character per pixel, drawn through `IconSource::pixels`.

use crabshell::prelude::*;

/// The colors the rows name; `.` is clear.
static PALETTE: &[(char, Color)] = &[
  ('k', Color::hex("#000000")),
  ('w', Color::hex("#ffffff")),
  ('l', Color::hex("#dfdfdf")),
  ('g', Color::hex("#c0c0c0")),
  ('d', Color::hex("#808080")),
  ('n', Color::hex("#000080")),
  ('B', Color::hex("#1084d0")),
  ('t', Color::hex("#008080")),
  ('c', Color::hex("#5fd7d7")),
  ('y', Color::hex("#ffff00")),
  ('Y', Color::hex("#c0a000")),
  ('r', Color::hex("#c00000")),
  ('G', Color::hex("#00a000")),
];

/// An icon's rows by name; an unknown name has none.
fn rows(name: &str) -> &'static [&'static str] {
  match name {
    "penguin" => PENGUIN,
    "computer" => COMPUTER,
    "folder" => FOLDER,
    "terminal" => TERMINAL,
    "programs" => PROGRAMS,
    "gear" => GEAR,
    "power" => POWER,
    "speaker" => SPEAKER,
    "speaker-mute" => SPEAKER_MUTE,
    "s-os" => S_OS,
    "s-kernel" => S_KERNEL,
    "s-cpu" => S_CPU,
    "s-ram" => S_RAM,
    "s-gpu" => S_GPU,
    "s-uptime" => S_UPTIME,
    "radio-off" => RADIO_OFF,
    "radio-on" => RADIO_ON,
    "check-off" => CHECK_OFF,
    "check-on" => CHECK_ON,
    "btn-close" => BTN_CLOSE,
    "btn-min" => BTN_MIN,
    "btn-help" => BTN_HELP,
    "mail" => MAIL,
    "mail-dnd" => MAIL_DND,
    "key" => KEY,
    "run" => RUN,
    "clip" => CLIP,
    "bluetooth" => BLUETOOTH,
    "control" => CONTROL,
    "sun" => SUN,
    "wired" => WIRED,
    "bluetooth-off" => BLUETOOTH_OFF,
    "moon" => MOON,
    "cloud" => CLOUD,
    "rain" => RAIN,
    "snow" => SNOW,
    "storm" => STORM,
    "note" => NOTE,
    "prev" => PREV,
    "next" => NEXT,
    "play" => PLAY,
    "pause" => PAUSE,
    _ => &[],
  }
}

/// An icon at a whole-number scale, so every pixel stays square and sharp. An
/// `Image`, since an `Icon` is square and some of these aren't.
pub fn icon(name: &'static str, scale: u32) -> Image {
  icon_dyn(move || name, scale)
}

/// An icon whose name follows a signal. Every name it gives has the first's size.
pub fn icon_dyn(name: impl Fn() -> &'static str + 'static, scale: u32) -> Image {
  let first = rows(name());
  let (w, h) = (first.first().map_or(0, |r| r.len()), first.len());
  Image::from_source(move || Some(IconSource::pixels(rows(name()), PALETTE)))
    .width(w as u32 * scale)
    .height(h as u32 * scale)
    .style(Style::new().shrink(0.0))
}

#[rustfmt::skip]
static PENGUIN: &[&str] = &[
    "......kkkk......",
    ".....kkkkkk.....",
    ".....kwkkwk.....",
    ".....kkkkkk.....",
    ".....kyyyyk.....",
    "....kkkyykkk....",
    "....kkwwwwkk....",
    "...kkwwwwwwkk...",
    "...kwwwwwwwlk...",
    "..kkwwwwwwwwlk..",
    "..kkwwwwwwwwlk..",
    "..kkwwwwwwwwlk..",
    "...kwwwwwwwlk...",
    "..yyykwwwwkyyy..",
    ".yyyyykkkkyyyyy.",
    "................",
];
#[rustfmt::skip]
static COMPUTER: &[&str] = &[
    "................",
    ".kkkkkkkkkkkkkk.",
    ".kwwwwwwwwwwwdk.",
    ".kwgkkkkkkkkgdk.",
    ".kwgkccttttkgdk.",
    ".kwgkctttttkgdk.",
    ".kwgkttttttkgdk.",
    ".kwgkttttttkgdk.",
    ".kwgkkkkkkkkgdk.",
    ".kwggggggggGgdk.",
    ".kddddddddddddk.",
    ".kkkkkkkkkkkkkk.",
    "......kddk......",
    "..kkkkkkkkkkkk..",
    "..kwwwwwwwwwdk..",
    "..kkkkkkkkkkkk..",
];
#[rustfmt::skip]
static FOLDER: &[&str] = &[
    "................",
    "................",
    "..kkkkkk........",
    ".kwyyyyyk.......",
    ".kyyyyyyykkkkkkk",
    ".kwwwwwwwwwwwwyk",
    ".kwyyyyyyyyyyyYk",
    ".kwyyyyyyyyyyyYk",
    ".kwyyyyyyyyyyyYk",
    ".kwyyyyyyyyyyyYk",
    ".kwyyyyyyyyyyyYk",
    ".kwyyyyyyyyyyyYk",
    ".kwyyyyyyyyyyyYk",
    ".kYYYYYYYYYYYYYk",
    ".kkkkkkkkkkkkkkk",
    "................",
];
#[rustfmt::skip]
static TERMINAL: &[&str] = &[
    "................",
    ".kkkkkkkkkkkkkk.",
    ".knnnnnnnnnnnnk.",
    ".kwwwwwwwwwwwdk.",
    ".kwkkkkkkkkkkdk.",
    ".kwkwkkkkkkkkdk.",
    ".kwkkwkkkkkkkdk.",
    ".kwkwkkwwwkkkdk.",
    ".kwkkkkkkkkkkdk.",
    ".kwkkkkkkkkkkdk.",
    ".kwkkkkkkkkkkdk.",
    ".kwkkkkkkkkkkdk.",
    ".kddddddddddddk.",
    ".kkkkkkkkkkkkkk.",
    "................",
    "................",
];
#[rustfmt::skip]
static PROGRAMS: &[&str] = &[
    "................",
    ".kkkkkkkkkkkkkk.",
    ".knnnnnnnnnnnnk.",
    ".kwwwwwwwwwwwdk.",
    ".kwrrrrggBBBBdk.",
    ".kwrrrrggBBBBdk.",
    ".kwrrrrggBBBBdk.",
    ".kwggggggggggdk.",
    ".kwGGGGggyyyydk.",
    ".kwGGGGggyyyydk.",
    ".kwGGGGggyyyydk.",
    ".kwggggggggggdk.",
    ".kddddddddddddk.",
    ".kkkkkkkkkkkkkk.",
];
#[rustfmt::skip]
static GEAR: &[&str] = &[
    "......kkkk......",
    "......kwwk......",
    "...kk.kwwk.kk...",
    "..kwwkwwwgkggk..",
    "..kwwwwwgggggk..",
    "...kwwwkkgggk...",
    "kkkwwwk..kggdkkk",
    "kwwwwk....kddddk",
    "kwwwgk....kddddk",
    "kkkgggk..kdddkkk",
    "...kgggkkdddk...",
    "..kggggddddddk..",
    "..kggkddddkddk..",
    "...kk.kddk.kk...",
    "......kddk......",
    "......kkkk......",
];
#[rustfmt::skip]
static POWER: &[&str] = &[
    ".......kk.......",
    ".......kk.......",
    ".......kk.......",
    "...kk..kk..kk...",
    "..kkk..kk..kkk..",
    "..kk...kk...kk..",
    ".kkk...kk...kkk.",
    ".kk..........kk.",
    ".kkk........kkk.",
    "..kk........kk..",
    "..kkk......kkk..",
    "...kkk....kkk...",
    "....kkkkkkkk....",
    ".....kkkkkk.....",
    "................",
    "................",
];
#[rustfmt::skip]
static SPEAKER: &[&str] = &[
    "................",
    "................",
    "................",
    "......k.........",
    ".....kk.........",
    "....kwk....k....",
    ".kkkwgk..k..k...",
    ".kwwggk...k..k..",
    ".kwgggk...k..k..",
    ".kgggdk...k..k..",
    ".kkkkdk..k..k...",
    "....kdk....k....",
    ".....kk.........",
    "......k.........",
    "................",
    "................",
];
#[rustfmt::skip]
static SPEAKER_MUTE: &[&str] = &[
    "................",
    "................",
    "................",
    "......k.........",
    ".....kk.........",
    "....kwk.........",
    ".kkkwgk..r...r..",
    ".kwwggk...r.r...",
    ".kwgggk....r....",
    ".kgggdk...r.r...",
    ".kkkkdk..r...r..",
    "....kdk.........",
    ".....kk.........",
    "......k.........",
    "................",
    "................",
];
#[rustfmt::skip]
static S_OS: &[&str] = &[
    "...kkk...",
    "..kwkwk..",
    "..kyyyk..",
    ".kkwwwkk.",
    ".kwwwwwk.",
    "kkwwwwwkk",
    ".kwwwwwk.",
    "yykwwwkyy",
    "yyykkkyyy",
];
#[rustfmt::skip]
static S_KERNEL: &[&str] = &[
    "kkkkkkkkk",
    "knnnnnnnk",
    "kkkkkkkkk",
    "kwkkkkkkk",
    "kkwkkkkkk",
    "kwkkwwwkk",
    "kkkkkkkkk",
    "kkkkkkkkk",
    ".........",
];
#[rustfmt::skip]
static S_CPU: &[&str] = &[
    ".k.k.k.k.",
    "kkkkkkkkk",
    ".kdddddk.",
    "kkdwwwdkk",
    ".kdwkwdk.",
    "kkdwwwdkk",
    ".kdddddk.",
    "kkkkkkkkk",
    ".k.k.k.k.",
];
#[rustfmt::skip]
static S_RAM: &[&str] = &[
    ".........",
    "kkkkkkkkk",
    "kGGGGGGGk",
    "kGkkGkkGk",
    "kGkkGkkGk",
    "kGGGGGGGk",
    "kYkYkYkYk",
    "kkkkkkkkk",
    ".........",
];
#[rustfmt::skip]
static S_GPU: &[&str] = &[
    ".........",
    "kkkkkkkkk",
    "kdddddddk",
    "kdkkkdddk",
    "kdkwkdGdk",
    "kdkkkdddk",
    "kkkkkkkkk",
    ".Y.Y.Y...",
    ".........",
];
#[rustfmt::skip]
static S_UPTIME: &[&str] = &[
    "..kkkkk..",
    ".kwwkwwk.",
    "kwwwkwwwk",
    "kwwwkwwwk",
    "kwwwkkkwk",
    "kwwwwwwwk",
    ".kwwwwwk.",
    "..kkkkk..",
    ".........",
];
#[rustfmt::skip]
static RADIO_OFF: &[&str] = &[
    "....dddd....",
    "..ddkkkkdd..",
    ".dkkwwwwklw.",
    ".dkwwwwwwlw.",
    "dkwwwwwwwwlw",
    "dkwwwwwwwwlw",
    "dkwwwwwwwwlw",
    "dkwwwwwwwwlw",
    ".dkwwwwwwlw.",
    ".dllwwwwllw.",
    "..wwllllww..",
    "....wwww....",
];
#[rustfmt::skip]
static RADIO_ON: &[&str] = &[
    "....dddd....",
    "..ddkkkkdd..",
    ".dkkwwwwklw.",
    ".dkwwwwwwlw.",
    "dkwwwkkwwwlw",
    "dkwwkkkkwwlw",
    "dkwwkkkkwwlw",
    "dkwwwkkwwwlw",
    ".dkwwwwwwlw.",
    ".dllwwwwllw.",
    "..wwllllww..",
    "....wwww....",
];
#[rustfmt::skip]
static CHECK_OFF: &[&str] = &[
    "ddddddddddddw",
    "dkkkkkkkkkklw",
    "dkwwwwwwwwwlw",
    "dkwwwwwwwwwlw",
    "dkwwwwwwwwwlw",
    "dkwwwwwwwwwlw",
    "dkwwwwwwwwwlw",
    "dkwwwwwwwwwlw",
    "dkwwwwwwwwwlw",
    "dkwwwwwwwwwlw",
    "dkwwwwwwwwwlw",
    "dlllllllllllw",
    "wwwwwwwwwwwww",
];
#[rustfmt::skip]
static CHECK_ON: &[&str] = &[
    "ddddddddddddw",
    "dkkkkkkkkkklw",
    "dkwwwwwwwwwlw",
    "dkwwwwwwwkwlw",
    "dkwwwwwwkkwlw",
    "dkwkwwwkkkwlw",
    "dkwkkwkkkwwlw",
    "dkwkkkkkwwwlw",
    "dkwwkkkwwwwlw",
    "dkwwwkwwwwwlw",
    "dkwwwwwwwwwlw",
    "dlllllllllllw",
    "wwwwwwwwwwwww",
];
#[rustfmt::skip]
static BTN_CLOSE: &[&str] = &[
    "kk....kk",
    ".kk..kk.",
    "..kkkk..",
    "...kk...",
    "..kkkk..",
    ".kk..kk.",
    "kk....kk",
];
#[rustfmt::skip]
static BTN_MIN: &[&str] = &[
    "........",
    "........",
    "........",
    "........",
    "........",
    "kkkkkk..",
    "kkkkkk..",
];
#[rustfmt::skip]
static BTN_HELP: &[&str] = &[
    "..kkkk..",
    ".kk..kk.",
    ".....kk.",
    "....kk..",
    "...kk...",
    "........",
    "...kk...",
];

#[rustfmt::skip]
static MAIL: &[&str] = &[
    "................",
    "................",
    "................",
    ".kkkkkkkkkkkkkk.",
    ".kwkwwwwwwwwkdk.",
    ".kwwkwwwwwwkwdk.",
    ".kwwwkwwwwkwwdk.",
    ".kwwwwkwwkwwwdk.",
    ".kwwwkwkkwkwwdk.",
    ".kwwkwwwwwwkwdk.",
    ".kwkwwwwwwwwkdk.",
    ".kkwwwwwwwwwwkk.",
    ".kddddddddddddk.",
    ".kkkkkkkkkkkkkk.",
    "................",
    "................",
];
#[rustfmt::skip]
static MAIL_DND: &[&str] = &[
    "................",
    "................",
    "................",
    ".kkkkkkkkkkkkkk.",
    ".kwkwwwwwwwwkdk.",
    ".kwwkwwwwwwrrdk.",
    ".kwwwkwwwwrrwdk.",
    ".kwwwwkwwrrwwdk.",
    ".kwwwkwkrrwkwdk.",
    ".kwwkwwrrwwkwdk.",
    ".kwkwwrrwwwwkdk.",
    ".kkwwrrwwwwwwkk.",
    ".kddddddddddddk.",
    ".kkkkkkkkkkkkkk.",
    "................",
    "................",
];

#[rustfmt::skip]
static KEY: &[&str] = &[
    "................",
    "....kkkk........",
    "...kyyyyk.......",
    "..kyykkyyk......",
    "..kykk.kyk......",
    "..kyk..kyk......",
    "..kyykkyyk......",
    "...kyyyyYk......",
    "....kyyYk.......",
    ".....kyYk.......",
    ".....kyYkk......",
    ".....kyYyyk.....",
    ".....kyYkk......",
    ".....kyYyk......",
    ".....kyYkk......",
    "......kk........",
];

#[rustfmt::skip]
static RUN: &[&str] = &[
    "................",
    ".kkkkkkkkkkkkkk.",
    ".knnnnnnnnnnnnk.",
    ".kwwwwwwwwwwwdk.",
    ".kwggggggggggdk.",
    ".kwgkkkkkkkkgdk.",
    ".kwgkwwwwwwdgdk.",
    ".kwgkwwwwwwdgdk.",
    ".kwgkddddddlgdk.",
    ".kwggggggggggdk.",
    ".kwgggggkkkkgdk.",
    ".kwgggggkwddkdk.",
    ".kwgggggkkkkgdk.",
    ".kddddddddddddk.",
    ".kkkkkkkkkkkkkk.",
    "................",
];
#[rustfmt::skip]
static CLIP: &[&str] = &[
    ".....kkkkkk.....",
    "..kkkkddddkkkk..",
    ".kYYkwggggdkYYk.",
    ".kYYkkkkkkkkYYk.",
    ".kYwwwwwwwwwwYk.",
    ".kYwkkkkkkkwwYk.",
    ".kYwwwwwwwwwwYk.",
    ".kYwkkkkkkwwwYk.",
    ".kYwwwwwwwwwwYk.",
    ".kYwkkkkkkkkwYk.",
    ".kYwwwwwwwwwwYk.",
    ".kYwkkkkkwwwwYk.",
    ".kYwwwwwwwwwwYk.",
    ".kYYYYYYYYYYYYk.",
    ".kkkkkkkkkkkkkk.",
    "................",
];

#[rustfmt::skip]
static BLUETOOTH: &[&str] = &[
    "................",
    "......nnnn......",
    ".....nnwnnn.....",
    "....nnnwwnnn....",
    "....nnnwnwnn....",
    "....nwnwnnwn....",
    "....nnwwnwnn....",
    "....nnnwwnnn....",
    "....nnnwwnnn....",
    "....nnwwnwnn....",
    "....nwnwnnwn....",
    "....nnnwnwnn....",
    "....nnnwwnnn....",
    ".....nnwnnn.....",
    "......nnnn......",
    "................",
];

#[rustfmt::skip]
static CONTROL: &[&str] = &[
    "................",
    ".kkkkkkkkkkkkkk.",
    ".knnnnnnnnnnnnk.",
    ".kwwwwwwwwwwwdk.",
    ".kwggggggggggdk.",
    ".kwgkkgggggggdk.",
    ".kwgkykggrrrgdk.",
    ".kwgkkgggggggdk.",
    ".kwggggggggggdk.",
    ".kwgkkgggggggdk.",
    ".kwgkBkggGGGgdk.",
    ".kwgkkgggggggdk.",
    ".kwggggggggggdk.",
    ".kddddddddddddk.",
    ".kkkkkkkkkkkkkk.",
    "................",
];

#[rustfmt::skip]
static SUN: &[&str] = &[
    "................",
    ".......Y........",
    "..Y....Y....Y...",
    "...Y.......Y....",
    "......kkk.......",
    ".....kyyyk......",
    "....kyyyyyk.....",
    "YY..kyyyyyk..YY.",
    "....kyyyyYk.....",
    ".....kyyYk......",
    "......kkk.......",
    "...Y.......Y....",
    "..Y....Y....Y...",
    ".......Y........",
    "................",
    "................",
];

#[rustfmt::skip]
static MOON: &[&str] = &[
    "................",
    "......kkkk......",
    "....kkwwwk......",
    "...kwwwwk.......",
    "..kwwwwk........",
    "..kwwwwk........",
    ".kwwwwk.........",
    ".kwwwwk.........",
    ".kwwwwwk........",
    ".kwwwwwwk.......",
    "..kwwwwwwkkkk...",
    "..kwwwwwwwwwwk..",
    "...kkwwwwwwkk...",
    ".....kkkkkk.....",
    "................",
    "................",
];
#[rustfmt::skip]
static CLOUD: &[&str] = &[
    "................",
    "................",
    "................",
    "......kkkk......",
    ".....kwwwwk.....",
    "...kkwwwwwwk....",
    "..kwwwwwwwwwkk..",
    "..kwwwwwwwwwwwk.",
    ".kwwwwwwwwwwwwk.",
    ".kwwwwwwwwwwwlk.",
    ".kllwwwwwwwllgk.",
    "..kggllllllggk..",
    "...kkkkkkkkkk...",
    "................",
    "................",
    "................",
];
#[rustfmt::skip]
static RAIN: &[&str] = &[
    "................",
    "......kkkk......",
    ".....kwwwwk.....",
    "...kkwwwwwwk....",
    "..kwwwwwwwwwkk..",
    ".kwwwwwwwwwwwwk.",
    ".kllwwwwwwwllgk.",
    "..kggllllllggk..",
    "...kkkkkkkkkk...",
    "................",
    "...B...B...B....",
    "..B...B...B.....",
    "................",
    "....B...B...B...",
    "...B...B...B....",
    "................",
];
#[rustfmt::skip]
static SNOW: &[&str] = &[
    "................",
    "......kkkk......",
    ".....kwwwwk.....",
    "...kkwwwwwwk....",
    "..kwwwwwwwwwkk..",
    ".kwwwwwwwwwwwwk.",
    ".kllwwwwwwwllgk.",
    "..kggllllllggk..",
    "...kkkkkkkkkk...",
    "................",
    "...c...c...c....",
    "..ccc.ccc.ccc...",
    "...c...c...c....",
    "................",
    ".....c...c......",
    "................",
];
#[rustfmt::skip]
static STORM: &[&str] = &[
    "................",
    "......kkkk......",
    ".....kddddk.....",
    "...kkddddddk....",
    "..kddddddddddk..",
    ".kddddddddddddk.",
    ".kddddddddddddk.",
    "..kdddddddddddk.",
    "...kkkkyykkkk...",
    ".......yy.......",
    "......yy........",
    ".....yyyyy......",
    "........yy......",
    ".......yy.......",
    "......y.........",
    "................",
];
#[rustfmt::skip]
static NOTE: &[&str] = &[
    "................",
    "......ggggggggg.",
    "......ggggggggg.",
    "......g.......g.",
    "......g.......g.",
    "......g.......g.",
    "......g.......g.",
    "......g.......g.",
    "......g.......g.",
    "...gggg....gggg.",
    "..ggggg...ggggg.",
    "..ggggg...ggggg.",
    "...ggg.....ggg..",
    "................",
    "................",
    "................",
];
#[rustfmt::skip]
static PREV: &[&str] = &[
    "k....k...k",
    "k...kk..kk",
    "k..kkk.kkk",
    "k.kkkkkkkk",
    "k..kkk.kkk",
    "k...kk..kk",
    "k....k...k",
];
#[rustfmt::skip]
static NEXT: &[&str] = &[
    "k...k....k",
    "kk..kk...k",
    "kkk.kkk..k",
    "kkkkkkkk.k",
    "kkk.kkk..k",
    "kk..kk...k",
    "k...k....k",
];
#[rustfmt::skip]
static PLAY: &[&str] = &[
    "..k.......",
    "..kk......",
    "..kkk.....",
    "..kkkk....",
    "..kkk.....",
    "..kk......",
    "..k.......",
];
#[rustfmt::skip]
static PAUSE: &[&str] = &[
    "..kk.kk...",
    "..kk.kk...",
    "..kk.kk...",
    "..kk.kk...",
    "..kk.kk...",
    "..kk.kk...",
    "..kk.kk...",
];

#[rustfmt::skip]
static WIRED: &[&str] = &[
    "................",
    "..kkkkkkkkkkkk..",
    "..kwwwwwwwwwdk..",
    "..kwttttttttdk..",
    "..kwttttttttdk..",
    "..kwttttttttdk..",
    "..kddddddddddk..",
    "..kkkkkkkkkkkk..",
    ".......kk.......",
    ".......kk.......",
    "..kkkkkkkkkkkk..",
    "..k..........k..",
    ".kkk........kkk.",
    ".kgk........kgk.",
    ".kkk........kkk.",
    "................",
];
#[rustfmt::skip]
static BLUETOOTH_OFF: &[&str] = &[
    "................",
    "......dddd......",
    ".....ddwddd.....",
    "....dddwwddd....",
    "....dddwdwdd....",
    "....dwdwddwd....",
    "....ddwwdwdd....",
    "....dddwwddd....",
    "....dddwwddd....",
    "....ddwwdwdd....",
    "....dwdwddwd....",
    "....dddwdwdd....",
    "....dddwwddd....",
    ".....ddwddd.....",
    "......dddd......",
    "................",
];

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn every_icon_is_rectangular_and_uses_known_colors() {
    let names = [
      "penguin",
      "computer",
      "folder",
      "terminal",
      "programs",
      "gear",
      "power",
      "speaker",
      "speaker-mute",
      "s-os",
      "s-kernel",
      "s-cpu",
      "s-ram",
      "s-gpu",
      "s-uptime",
      "radio-off",
      "radio-on",
      "check-off",
      "check-on",
      "btn-close",
      "btn-min",
      "btn-help",
      "mail",
      "mail-dnd",
      "key",
      "run",
      "clip",
      "bluetooth",
      "control",
      "sun",
      "wired",
      "bluetooth-off",
      "moon",
      "cloud",
      "rain",
      "snow",
      "storm",
      "note",
      "prev",
      "next",
      "play",
      "pause",
    ];
    for name in names {
      let rows = rows(name);
      assert!(!rows.is_empty(), "{name} is empty");
      let w = rows[0].len();
      for row in rows {
        assert_eq!(row.len(), w, "{name} has a ragged row");
        assert!(
          row
            .chars()
            .all(|c| c == '.' || PALETTE.iter().any(|(p, _)| *p == c)),
          "{name}: {row}"
        );
      }
    }
  }
}
