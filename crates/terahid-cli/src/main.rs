use serde::Deserialize;
use std::{
    env,
    error::Error,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use terahid_core::{
    CONFIG_DIRECTORY, CONFIG_FILE, Config, Context, Decision, Device, Engine, Event,
    KeyboardLayout, Modifier, Modifiers, Origin, Phase, Point, Trigger,
};

type CliResult<T> = Result<T, Box<dyn Error>>;
const HELP: &str = "Usage: terahid-cli [--config FILE] <check|show|defaults|simulate INPUT|--version>\n\
\n  check           Validate the effective configuration\n\
  show            Print the effective configuration as TOML\n\
  defaults        Print built-in defaults without reading a file\n\
  simulate INPUT  Evaluate a TOML event list; use - for standard input\n";

fn main() -> ExitCode {
    if let Err(error) = run(env::args_os().skip(1)) {
        eprintln!("terahid-cli: {error}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn run(mut args: impl Iterator<Item = OsString>) -> CliResult<()> {
    let mut command = args.next();
    let explicit = if command.as_deref() == Some(OsStr::new("--config")) {
        let path = args.next().ok_or("--config requires a file path")?;
        command = args.next();
        if command.is_none() {
            return Err("a command is required after --config FILE".into());
        }
        Some(PathBuf::from(path))
    } else {
        None
    };
    let mut stdout = io::stdout().lock();
    match command.as_ref().and_then(|c| c.to_str()) {
        None if command.is_none() => stdout.write_all(HELP.as_bytes())?,
        Some("--help" | "-h") => {
            no_extra(&mut args)?;
            stdout.write_all(HELP.as_bytes())?;
        }
        Some("--version" | "-V") => {
            no_extra(&mut args)?;
            writeln!(stdout, "terahid-cli {}", terahid_core::version_label())?;
        }
        Some("defaults") => {
            no_extra(&mut args)?;
            if explicit.is_some() {
                return Err("defaults does not accept --config".into());
            }
            write!(stdout, "{}", Config::default().to_toml()?)?;
        }
        Some("check" | "show") => {
            no_extra(&mut args)?;
            let config = load(explicit.as_deref())?;
            if command.as_deref() == Some(OsStr::new("show")) {
                write!(stdout, "{}", config.to_toml()?)?;
            } else {
                writeln!(stdout, "Configuration is valid.")?;
            }
        }
        Some("simulate") => {
            let input = args.next().ok_or("simulate requires an input path or -")?;
            no_extra(&mut args)?;
            let config = load(explicit.as_deref())?;
            let engine = Engine::compile(&config)?;
            let text = if input == "-" {
                let mut text = String::new();
                io::stdin().lock().read_to_string(&mut text)?;
                text
            } else {
                read_file(Path::new(&input))?
            };
            simulate(&engine, &text, &mut stdout)?;
        }
        _ => return Err("unknown command (see --help)".into()),
    }
    Ok(())
}
fn no_extra(args: &mut impl Iterator<Item = OsString>) -> CliResult<()> {
    if args.next().is_some() {
        return Err("unexpected extra arguments (see --help)".into());
    }
    Ok(())
}
fn read_file(path: &Path) -> CliResult<String> {
    fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()).into())
}
fn load(explicit: Option<&Path>) -> CliResult<Config> {
    if let Some(path) = explicit {
        return Config::parse(&read_file(path)?)
            .map_err(|error| format!("{}: {error}", path.display()).into());
    }
    let home = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .or_else(|| env::var_os("USERPROFILE").filter(|value| !value.is_empty()));
    if let Some(home) = home {
        let path = PathBuf::from(home).join(CONFIG_DIRECTORY).join(CONFIG_FILE);
        match fs::read_to_string(&path) {
            Ok(text) => {
                Config::parse(&text).map_err(|error| format!("{}: {error}", path.display()).into())
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                match fs::symlink_metadata(&path) {
                    Err(missing) if missing.kind() == io::ErrorKind::NotFound => {
                        Ok(Config::default())
                    }
                    _ => Err(format!("{}: {error}", path.display()).into()),
                }
            }
            Err(error) => Err(format!("{}: {error}", path.display()).into()),
        }
    } else {
        Ok(Config::default())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InputList {
    events: Vec<Input>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    trigger: Option<Trigger>,
    drawing: Option<Drawing>,
    app: Option<String>,
    device: Option<InputDevice>,
    layout: Option<KeyboardLayout>,
    #[serde(default)]
    modifiers: Vec<Modifier>,
    #[serde(default)]
    phase: Phase,
    #[serde(default)]
    origin: Origin,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Drawing {
    button: u8,
    points: Vec<Point>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InputDevice {
    vendor: u16,
    product: u16,
    name: Option<String>,
    serial: Option<String>,
}

fn simulate(engine: &Engine<'_>, text: &str, out: &mut impl Write) -> CliResult<()> {
    let list: InputList = toml::from_str(text)?;
    // 1 件でも入力が不正なら、途中の結果を「成功」として出力しない。
    let decisions = list
        .events
        .iter()
        .enumerate()
        .map(|(i, input)| {
            evaluate_input(engine, input).map_err(|e| format!("events[{}]: {e}", i + 1))
        })
        .collect::<Result<Vec<_>, _>>()?;
    for (i, decision) in decisions.iter().enumerate() {
        match decision {
            Decision::PassThrough => writeln!(out, "{}\tpass-through", i + 1)?,
            Decision::Apply(action) => {
                writeln!(out, "{}\tapply\t{}", i + 1, toml::Value::try_from(action)?)?
            }
        }
    }
    Ok(())
}
fn evaluate_input<'a>(engine: &Engine<'a>, input: &Input) -> CliResult<Decision<'a>> {
    for (i, modifier) in input.modifiers.iter().enumerate() {
        if input.modifiers[..i].contains(modifier) {
            return Err("duplicate modifier".into());
        }
    }
    let drawing_trigger;
    let trigger = match (&input.trigger, &input.drawing) {
        (Some(trigger), None) => trigger,
        (None, Some(drawing)) => {
            if !(1..=32).contains(&drawing.button) {
                return Err("button must be in 1..=32".into());
            }
            if input.phase != Phase::Press {
                return Err("a drawing must use the press phase".into());
            }
            let Some(gesture) = engine.recognize_gesture(&drawing.points) else {
                return Ok(Decision::PassThrough);
            };
            drawing_trigger = Trigger::Gesture {
                button: drawing.button,
                gesture: gesture.into(),
            };
            &drawing_trigger
        }
        _ => return Err("expected exactly one of trigger or drawing".into()),
    };
    if let Trigger::Button { button } | Trigger::Gesture { button, .. } = trigger
        && !(1..=32).contains(button)
    {
        return Err("button must be in 1..=32".into());
    }
    let device = input.device.as_ref().map(|d| Device {
        vendor: d.vendor,
        product: d.product,
        name: d.name.as_deref(),
        serial: d.serial.as_deref(),
    });
    Ok(engine.evaluate(&Event {
        trigger,
        phase: input.phase,
        origin: input.origin,
        context: Context {
            app: input.app.as_deref(),
            device,
            layout: input.layout,
            modifiers: Modifiers::new(&input.modifiers),
        },
    }))
}
