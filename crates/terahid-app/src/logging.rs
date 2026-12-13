//! 記録の書き出し。保存先は ~/Library/Logs/terahid/（PLAN §5）。内容は種別ごとの件数・処理時間・
//! 出来事の名前だけで、打った文字・押したキーの種類・アプリ名は書かない。
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn default_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    home.join("Library/Logs/terahid")
}

pub fn unix_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// 出来事を 1 行追記する（`<unix ミリ秒>\t<pid>\t<内容>`）。失敗しても本体は止めない。
pub fn append_event(dir: &Path, line: &str) {
    let _ = fs::create_dir_all(dir);
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(dir.join("events.log")) {
        let _ = writeln!(file, "{}\t{}\t{}", unix_ms(), std::process::id(), line);
    }
}

/// 終了時の統計を `stats-<unix 秒>-<pid>.json` に書く。書けたパスを返す。
pub fn write_stats(dir: &Path, json: &str) -> Option<PathBuf> {
    fs::create_dir_all(dir).ok()?;
    let name = format!("stats-{}-{}.json", unix_ms() / 1000, std::process::id());
    let path = dir.join(name);
    fs::write(&path, format!("{json}\n")).ok()?;
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_events_and_stats_into_the_given_directory() {
        let dir = std::env::temp_dir().join(format!("terahid-log-test-{}", std::process::id()));
        append_event(&dir, "ModeChanged(Paused)");
        append_event(&dir, "TapReenabled");
        let events = fs::read_to_string(dir.join("events.log")).expect("events.log");
        assert_eq!(events.lines().count(), 2);
        assert!(events.lines().all(|l| l.split('\t').count() == 3));
        let path = write_stats(&dir, "{\"a\":1}").expect("stats");
        assert_eq!(fs::read_to_string(path).expect("読める").trim(), "{\"a\":1}");
        let _ = fs::remove_dir_all(&dir);
    }
}
