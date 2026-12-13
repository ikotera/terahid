//! 起動引数。標準ライブラリだけで解釈する。
use std::path::PathBuf;

pub const HELP: &str = "\
Usage: terahid [options]

  --config FILE            Configuration file (default: ~/.config/terahid/config.toml)
  --auto-exit-secs N       Quit by itself after N seconds (default: never)
  --no-input               Menu bar only: no event tap, no HID observation, no hotkeys
  --no-hid                 Skip the IOHIDManager observation (keep the event tap)
  --hotkeys                Register the hotkey rules of the configuration (Carbon RegisterEventHotKey)
  --request-permissions    Ask macOS for the missing permissions once (shows system dialogs)
  --inject-delay-us N      Test aid: make every callback take N more microseconds (max 50000)
  --log-dir DIR            Where statistics and events are written (default: ~/Library/Logs/terahid)
  --print-menu             Print the menu item titles as JSON at start (for checking without a screenshot)
  --version                Print the version
";

#[derive(Debug, Default, PartialEq)]
pub struct Args {
    pub config: Option<PathBuf>,
    pub auto_exit_secs: Option<f64>,
    pub no_input: bool,
    pub no_hid: bool,
    pub hotkeys: bool,
    pub request_permissions: bool,
    pub inject_delay_us: u32,
    pub log_dir: Option<PathBuf>,
    pub print_menu: bool,
    pub version: bool,
    pub help: bool,
}

pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut out = Args::default();
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--config" => out.config = Some(PathBuf::from(value("--config")?)),
            "--auto-exit-secs" => {
                let secs: f64 = value("--auto-exit-secs")?
                    .parse()
                    .map_err(|_| "--auto-exit-secs expects a number".to_string())?;
                if !secs.is_finite() || secs <= 0.0 {
                    return Err("--auto-exit-secs must be greater than 0".into());
                }
                out.auto_exit_secs = Some(secs);
            }
            "--inject-delay-us" => {
                out.inject_delay_us = value("--inject-delay-us")?
                    .parse()
                    .map_err(|_| "--inject-delay-us expects an integer".to_string())?;
            }
            "--log-dir" => out.log_dir = Some(PathBuf::from(value("--log-dir")?)),
            "--no-input" => out.no_input = true,
            "--no-hid" => out.no_hid = true,
            "--hotkeys" => out.hotkeys = true,
            "--request-permissions" => out.request_permissions = true,
            "--print-menu" => out.print_menu = true,
            "--version" | "-V" => out.version = true,
            "--help" | "-h" => out.help = true,
            // Finder が付ける -psn_… は無視する
            other if other.starts_with("-psn_") => {}
            other => return Err(format!("unknown option {other:?} (see --help)")),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_all(list: &[&str]) -> Result<Args, String> {
        parse(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn defaults_run_everything_with_no_auto_exit() {
        let a = parse_all(&[]).expect("既定");
        assert_eq!(a, Args::default());
        assert!(a.auto_exit_secs.is_none() && !a.no_input);
    }

    #[test]
    fn handson_arguments() {
        let a = parse_all(&["--auto-exit-secs", "120", "--hotkeys", "--inject-delay-us", "2000", "--config", "x.toml"])
            .expect("立ち会いの引数");
        assert_eq!(a.auto_exit_secs, Some(120.0));
        assert!(a.hotkeys);
        assert_eq!(a.inject_delay_us, 2000);
        assert_eq!(a.config.as_deref(), Some(std::path::Path::new("x.toml")));
    }

    #[test]
    fn bad_arguments_are_rejected() {
        assert!(parse_all(&["--auto-exit-secs", "0"]).is_err());
        assert!(parse_all(&["--auto-exit-secs", "abc"]).is_err());
        assert!(parse_all(&["--auto-exit-secs"]).is_err());
        assert!(parse_all(&["--nope"]).is_err());
        assert!(parse_all(&["-psn_0_12345"]).is_ok());
    }
}
