//! How long ago something was, in words.

use std::time::SystemTime;

/// How long ago something happened, like "2 hours ago".
pub fn ago(time: SystemTime, now: SystemTime) -> String {
    // The clock of the computer may have been changed. Then this counts as "just now".
    let seconds = now.duration_since(time).unwrap_or_default().as_secs();
    let (count, unit) = match seconds {
        0..60 => return "less than a minute ago".to_owned(),
        60..3_600 => (seconds / 60, "minute"),
        3_600..86_400 => (seconds / 3_600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural} ago")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn ages_are_easy_to_read() {
        let now = SystemTime::now();
        let text = |seconds| ago(now - Duration::from_secs(seconds), now);
        assert_eq!(text(59), "less than a minute ago");
        assert_eq!(text(60), "1 minute ago");
        assert_eq!(text(7_300), "2 hours ago");
        assert_eq!(text(200_000), "2 days ago");
        assert_eq!(
            ago(now + Duration::from_secs(5), now),
            "less than a minute ago"
        );
    }
}
