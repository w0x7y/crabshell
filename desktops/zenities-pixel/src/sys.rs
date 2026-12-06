//! Text for the system facts and calendar math. Nothing here runs on a timer.

use crabshell::jiff::civil::Date;

/// "13th Gen Intel(R) Core(TM) i7-13700K" -> "Intel i7-13700K".
pub fn short_cpu(model: &str) -> String {
  let words: Vec<&str> = model
    .split_whitespace()
    .filter(|w| {
      !w.contains("Gen")
        && !w.ends_with("th")
        && !w.ends_with("-Core")
        && *w != "Processor"
        && *w != "CPU"
    })
    .map(|w| w.trim_end_matches("(R)").trim_end_matches("(TM)"))
    .filter(|w| *w != "Core" && *w != "@" && !w.ends_with("GHz") && !w.is_empty())
    .collect();
  words.join(" ")
}

pub fn format_uptime(secs: u64) -> String {
  let (d, h, m) = (secs / 86_400, secs / 3600 % 24, secs / 60 % 60);
  match (d, h) {
    (0, 0) => format!("{m}m"),
    (0, _) => format!("{h}h {m}m"),
    _ => format!("{d}d {h}h {m}m"),
  }
}

/// Day cells for a Monday-first month grid: blanks before the 1st, then 1..=days.
pub fn month_cells(month: Date) -> (usize, usize) {
  let first = month.first_of_month();
  let blanks = first.weekday().to_monday_zero_offset() as usize;
  (blanks, first.days_in_month() as usize)
}

pub fn shift_month(date: Date, months: i32) -> Date {
  let first = date.first_of_month();
  let total = first.year() as i32 * 12 + first.month() as i32 - 1 + months;
  Date::new(
    (total.div_euclid(12)) as i16,
    (total.rem_euclid(12) + 1) as i8,
    1,
  )
  .unwrap_or(first)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn cpu_names_shorten() {
    assert_eq!(
      short_cpu("13th Gen Intel(R) Core(TM) i7-13700K"),
      "Intel i7-13700K"
    );
    assert_eq!(
      short_cpu("Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz"),
      "Intel i5-8250U"
    );
    assert_eq!(
      short_cpu("AMD Ryzen 7 7800X3D 8-Core Processor"),
      "AMD Ryzen 7 7800X3D"
    );
  }

  #[test]
  fn uptime_formats() {
    assert_eq!(format_uptime(420), "7m");
    assert_eq!(format_uptime(9 * 3600 + 7 * 60), "9h 7m");
    assert_eq!(format_uptime(2 * 86_400 + 3600), "2d 1h 0m");
  }

  #[test]
  fn months() {
    // June 2025 starts on a Sunday, as in the reference calendar.
    assert_eq!(month_cells(Date::new(2025, 6, 16).unwrap()), (6, 30));
    assert_eq!(month_cells(Date::new(2026, 12, 4).unwrap()), (1, 31));
    assert_eq!(
      shift_month(Date::new(2026, 12, 31).unwrap(), 1),
      Date::new(2027, 1, 1).unwrap()
    );
    assert_eq!(
      shift_month(Date::new(2026, 1, 15).unwrap(), -1),
      Date::new(2025, 12, 1).unwrap()
    );
  }
}
