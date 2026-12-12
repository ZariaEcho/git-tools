use chrono::{DateTime, Local};

pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Local>;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Local> {
        Local::now()
    }
}

pub fn commit_message(now: DateTime<Local>, note: &str) -> String {
    let head = now.format("更新 %Y-%m-%d %H:%M").to_string();
    let note = note.trim();
    if note.is_empty() {
        head
    } else {
        format!("{head}\n\n{note}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn default_message_and_optional_note() {
        let now = Local.with_ymd_and_hms(2026, 12, 12, 17, 46, 0).unwrap();
        assert_eq!(commit_message(now, ""), "更新 2026-12-12 17:46");
        assert_eq!(
            commit_message(now, "  改了标题  "),
            "更新 2026-12-12 17:46\n\n改了标题"
        );
    }
}
