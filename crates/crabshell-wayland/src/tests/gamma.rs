//! Night light's ramps.

use crate::gamma::{ramps, white_point};

#[test]
fn six_thousand_five_hundred_kelvin_leaves_colors_as_they_are() {
  assert_eq!(white_point(6500), [1.0, 1.0, 1.0]);
  assert_eq!(
    ramps(3, 6500),
    [0, 32768, 65535, 0, 32768, 65535, 0, 32768, 65535]
  );
}

#[test]
fn a_warmer_light_keeps_red_and_takes_more_blue_than_green() {
  let [red, green, blue] = white_point(4500);
  assert_eq!(red, 1.0);
  assert!(blue < green && green < 1.0, "{green} {blue}");
  let [_, green_3000, blue_3000] = white_point(3000);
  assert!(green_3000 < green && blue_3000 < blue, "warmer still");
  let ramps = ramps(256, 4500);
  assert_eq!(ramps.len(), 768, "red, green and blue, one after another");
  assert_eq!(ramps[255], 65535, "red ends at full");
  assert_eq!(ramps[511], (green * 65535.0).round() as u16);
  assert_eq!(ramps[767], (blue * 65535.0).round() as u16);
  assert!(
    ramps[..256].windows(2).all(|pair| pair[0] <= pair[1]),
    "rising"
  );
}

#[test]
fn a_ramp_of_one_entry_is_black() {
  assert_eq!(ramps(1, 4500), [0, 0, 0]);
}
