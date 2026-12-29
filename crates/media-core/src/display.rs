//! Human-readable formatters for download progress; anything unknown renders as `--`.

const SIZE_UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
const PLACEHOLDER: &str = "--";

fn usable(value: Option<f64>) -> Option<f64> {
    value.filter(|number| number.is_finite() && *number >= 0.0)
}

/// Decimal units (KB = 1000 B), matching what YouTube and file managers show.
pub fn format_bytes(bytes: Option<f64>) -> String {
    let Some(mut value) = usable(bytes) else {
        return PLACEHOLDER.to_owned();
    };
    let mut unit = 0;
    while value >= 1000.0 && unit < SIZE_UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let digits = usize::from(unit != 0 && value < 100.0);
    let scale = if digits == 1 { 10.0 } else { 1.0 };
    // Round first: `{:.1}` alone rounds 1.25 to "1.2".
    let rounded = (value * scale).round() / scale;
    format!("{rounded:.digits$} {}", SIZE_UNITS[unit])
}

pub fn format_speed(bytes_per_sec: Option<f64>) -> String {
    match usable(bytes_per_sec) {
        Some(speed) if speed != 0.0 => format!("{}/s", format_bytes(Some(speed))),
        _ => PLACEHOLDER.to_owned(),
    }
}

/// `m:ss`, or `h:mm:ss` past an hour.
pub fn format_duration(seconds: Option<f64>) -> String {
    let Some(value) = usable(seconds) else {
        return PLACEHOLDER.to_owned();
    };
    // .NET Math.Round is half-to-even.
    let total = value.round_ties_even() as u64;
    let (hours, minutes, secs) = (total / 3600, total % 3600 / 60, total % 60);
    if hours != 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes}:{secs:02}")
    }
}

/// Keeps the input's separator style so the path goes straight back to the OS.
pub fn parent_dir(file_path: &str) -> &str {
    match file_path.rfind(['\\', '/']) {
        Some(0) => &file_path[..1],
        Some(index) => &file_path[..index],
        None => "",
    }
}

#[cfg(test)]
mod tests;
