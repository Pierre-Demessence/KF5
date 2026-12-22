//! The command line: the options, the usage text and the exit codes. `src/main.rs` only calls
//! [`run`], so the tests call the parsing directly.

use std::path::PathBuf;

use crate::app::{self, WindowOptions};
use crate::game::Start;
use crate::game::combat::Weapon;
use crate::game::items::Slot;
use crate::headless::{self, Menu, Shot};
use crate::render::MAX_SIZE;
use crate::world::views;

/// The names `--slot` takes, in the order of the screen.
const SLOT_NAMES: [(&str, Slot); 4] = [
    ("weapon", Slot::Weapon),
    ("head", Slot::Head),
    ("body", Slot::Body),
    ("legs", Slot::Legs),
];

/// The size of the window and of a screenshot when `--size` is not given.
const DEFAULT_SIZE: (u32, u32) = (1280, 720);
/// The lines of the 3D picture when `--lines` is not given.
const DEFAULT_LINES: u32 = 540;
/// The seed of the level's scatter when `--seed` is not given.
const DEFAULT_SEED: u64 = 1;
/// Where the window's player starts when `--start` is not given.
const DEFAULT_START: Start = Start::Ravine;

#[derive(Debug, PartialEq)]
enum Command {
    /// Open the window.
    Window(WindowOptions),
    /// Draw the view without a window, write it as a picture and exit.
    Screenshot { path: PathBuf, shot: Shot },
    /// Paint every texture without a window or a GPU, write the sheet of them and exit.
    Textures { path: PathBuf },
}

#[derive(Debug, PartialEq, Eq)]
enum CliError {
    Help,
    Usage(String),
}

fn usage() -> String {
    format!(
        "Usage: kf5 [options]\n\
         \n\
         With no option a window opens.\n\
         \n\
         Options:\n\
         \x20 --viewer        open the model viewer (F6 in game, Esc to return). Drag to rotate, right drag to pan, wheel to zoom\n\
         \x20 --screenshot F  draw a view without a window, write it to the PNG file F and exit (needs a GPU)\n\
         \x20 --view NAME     the view --screenshot draws: {} (default {})\n\
         \x20 --time T        the seconds of the play clock at the --screenshot's frame, for the flicker, the clouds, the motes and the sparks (default 0)\n\
         \x20 --yaw DEG       turn the --screenshot's camera to face DEG degrees clockwise from north, 0 being north (default: the view's own); it does not apply to --view item-get and --view stranger, where the player must face the hatchet to take it and the stranger to talk to him\n\
         \x20 --hud           draw the overlay over the --screenshot: the HUD at full health with a full red bar and, in --view item-get, the item's name and, in --view stranger, what he says\n\
         \x20 --menu NAME     the screen the --screenshot draws in place of a view: {}; it does not go with --view, --hud or --yaw. The equipment screen shows every item taken, the cap, the coat and the boots worn and the --weapon worn (default hatchet), and --time is the seconds it has been open, which turn the item. The pause menu is drawn over the default view, dimmed, with the HUD; the title over the dimmed forest, and --time is the seconds it has been up, which move the motes. The closing screen is its two sentences and its prompt over black\n\
         \x20 --slot NAME     the slot --menu equipment shows: {} (default weapon)\n\
         \x20 --seed N        the seed of the scatter of trees, rocks and motes (default {DEFAULT_SEED}); nothing else changes with it\n\
         \x20 --start NAME    where the window's player starts: {} (default {}); forest and gate also give worn items and herbs, ravine and stranger nothing. With it the window opens on the game, ravine with the player waking; without it, on the title\n\
         \x20 --weapon NAME   a weapon to take and put in hand at the window's start, in place of the start's own: {} (default: the start's own, which ravine and stranger do not have). A --screenshot draws a weapon only when this is given, except --view ravine-fight, which draws the hatchet unless this says the maul, --view item-get, which draws none (the item the player takes is in the view), and --menu equipment, which wears the hatchet unless this says the maul\n\
         \x20 --bench SECONDS measure the window's frame rate: it opens without taking the focus, ignores the keyboard and the mouse, turns the player once round, counts the frames of SECONDS (above 0) after a second of warm-up, prints one line and exits\n\
         \x20 --textures F    paint every texture, write the sheet of them to the PNG file F, name them on stdout and exit (no window, no GPU)\n\
         \x20 --size WxH      the window's first size, or the --screenshot picture's size, each side from 1 to {MAX_SIZE} (default {}x{})\n\
         \x20 --lines N       the lines of the 3D picture, 1 to {MAX_SIZE} (default {DEFAULT_LINES}): it has the window's shape and is enlarged to fill it\n\
         \x20 --vsync on|off  wait for the display's refresh in the window (default on)\n\
         \x20 -h, --help      print this text\n",
        views::NAMES.join(", "),
        views::DEFAULT,
        Menu::NAMES.join(", "),
        SLOT_NAMES.map(|(name, _)| name).join(", "),
        Start::NAMES.join(", "),
        Start::NAMES[DEFAULT_START as usize],
        Weapon::NAMES.join(", "),
        DEFAULT_SIZE.0,
        DEFAULT_SIZE.1
    )
}

/// The value after `option`, or a usage error that says what it needs.
fn value(
    args: &mut impl Iterator<Item = String>,
    option: &str,
    needs: &str,
) -> Result<String, CliError> {
    args.next()
        .ok_or_else(|| CliError::Usage(format!("{option} needs {needs}")))
}

/// `WxH` with both sides from 1 to `MAX_SIZE`.
fn parse_size(text: &str) -> Option<(u32, u32)> {
    let (width, height) = text.split_once('x')?;
    let side = |s: &str| s.parse::<u32>().ok().filter(|n| (1..=MAX_SIZE).contains(n));
    Some((side(width)?, side(height)?))
}

/// The file name after `option`: not empty.
fn file_name(args: &mut impl Iterator<Item = String>, option: &str) -> Result<PathBuf, CliError> {
    let text = value(args, option, "a file name")?;
    if text.is_empty() {
        return Err(CliError::Usage(format!("{option} needs a file name")));
    }
    Ok(PathBuf::from(text))
}

/// A finite number after `option` that is `at_least` or more; `needs` says what it is.
fn number(
    args: &mut impl Iterator<Item = String>,
    option: &str,
    needs: &str,
    at_least: f32,
) -> Result<f32, CliError> {
    let text = value(args, option, needs)?;
    text.parse::<f32>()
        .ok()
        .filter(|n| n.is_finite() && *n >= at_least)
        .ok_or_else(|| CliError::Usage(format!("{option} needs {needs}, got '{text}'")))
}

/// A finite number after `option` that is above 0; `needs` says what it is.
fn number_above_zero(
    args: &mut impl Iterator<Item = String>,
    option: &str,
    needs: &str,
) -> Result<f32, CliError> {
    let text = value(args, option, needs)?;
    text.parse::<f32>()
        .ok()
        .filter(|n| n.is_finite() && *n > 0.0)
        .ok_or_else(|| CliError::Usage(format!("{option} needs {needs}, got '{text}'")))
}

/// What the options chose, before the command they go with is known.
#[derive(Default)]
struct Options {
    screenshot: Option<PathBuf>,
    textures: Option<PathBuf>,
    size: Option<(u32, u32)>,
    lines: Option<u32>,
    vsync: Option<bool>,
    seed: Option<u64>,
    view: Option<String>,
    time: Option<f32>,
    yaw: Option<f32>,
    hud: bool,
    viewer: bool,
    /// `--menu`: the screen's name, one of [`Menu::NAMES`].
    menu: Option<String>,
    slot: Option<Slot>,
    start: Option<Start>,
    weapon: Option<Weapon>,
    bench: Option<f32>,
}

fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Command, CliError> {
    let mut options = Options::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Err(CliError::Help),
            "--screenshot" => options.screenshot = Some(file_name(&mut args, "--screenshot")?),
            "--textures" => options.textures = Some(file_name(&mut args, "--textures")?),
            "--size" => {
                let text = value(&mut args, "--size", "a size such as 1280x720")?;
                options.size = Some(parse_size(&text).ok_or_else(|| {
                    CliError::Usage(format!(
                        "--size needs WxH with both from 1 to {MAX_SIZE}, got '{text}'"
                    ))
                })?);
            }
            "--lines" => {
                let text = value(&mut args, "--lines", "a number")?;
                options.lines = Some(
                    text.parse::<u32>()
                        .ok()
                        .filter(|n| (1..=MAX_SIZE).contains(n))
                        .ok_or_else(|| {
                            CliError::Usage(format!(
                                "--lines needs a whole number from 1 to {MAX_SIZE}, got '{text}'"
                            ))
                        })?,
                );
            }
            "--vsync" => {
                let text = value(&mut args, "--vsync", "on or off")?;
                options.vsync = Some(match text.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => {
                        return Err(CliError::Usage(format!(
                            "--vsync needs on or off, got '{text}'"
                        )));
                    }
                });
            }
            "--seed" => {
                let text = value(&mut args, "--seed", "a whole number")?;
                options.seed = Some(text.parse::<u64>().map_err(|_| {
                    CliError::Usage(format!("--seed needs a whole number from 0, got '{text}'"))
                })?);
            }
            "--view" => {
                let text = value(&mut args, "--view", "a view name")?;
                if !views::NAMES.contains(&text.as_str()) {
                    return Err(CliError::Usage(format!(
                        "--view needs one of {}, got '{text}'",
                        views::NAMES.join(", ")
                    )));
                }
                options.view = Some(text);
            }
            "--time" => {
                let needs = "a number of seconds, 0 or more";
                options.time = Some(number(&mut args, "--time", needs, 0.0)?);
            }
            "--yaw" => {
                let needs = "a number of degrees";
                options.yaw = Some(number(&mut args, "--yaw", needs, f32::NEG_INFINITY)?);
            }
            "--viewer" => options.viewer = true,
            "--hud" => options.hud = true,
            "--menu" => {
                let text = value(&mut args, "--menu", "a screen name")?;
                if !Menu::NAMES.contains(&text.as_str()) {
                    return Err(CliError::Usage(format!(
                        "--menu needs one of {}, got '{text}'",
                        Menu::NAMES.join(", ")
                    )));
                }
                options.menu = Some(text);
            }
            "--slot" => {
                let text = value(&mut args, "--slot", "a slot name")?;
                let slot = SLOT_NAMES.iter().find(|(name, _)| *name == text);
                options.slot = Some(slot.map(|&(_, slot)| slot).ok_or_else(|| {
                    CliError::Usage(format!(
                        "--slot needs one of {}, got '{text}'",
                        SLOT_NAMES.map(|(name, _)| name).join(", ")
                    ))
                })?);
            }
            "--start" => {
                let text = value(&mut args, "--start", "a start name")?;
                options.start = Some(Start::named(&text).ok_or_else(|| {
                    CliError::Usage(format!(
                        "--start needs one of {}, got '{text}'",
                        Start::NAMES.join(", ")
                    ))
                })?);
            }
            "--weapon" => {
                let text = value(&mut args, "--weapon", "a weapon name")?;
                options.weapon = Some(Weapon::named(&text).ok_or_else(|| {
                    CliError::Usage(format!(
                        "--weapon needs one of {}, got '{text}'",
                        Weapon::NAMES.join(", ")
                    ))
                })?);
            }
            "--bench" => {
                let needs = "a number of seconds above 0";
                options.bench = Some(number_above_zero(&mut args, "--bench", needs)?);
            }
            other => return Err(CliError::Usage(format!("unknown option '{other}'"))),
        }
    }
    options.into_command()
}

impl Options {
    /// The command the options ask for, or the usage error that says which do not go together.
    fn into_command(self) -> Result<Command, CliError> {
        if self.viewer
            && (self.textures.is_some() || self.screenshot.is_some() || self.bench.is_some())
        {
            return Err(CliError::Usage(
                "--viewer cannot be combined with --textures, --screenshot or --bench".into(),
            ));
        }
        if let Some(path) = self.textures {
            // The sheet has a size of its own, nothing to sync and no level behind it, so no option
            // of the other two commands applies.
            let others = self.screenshot.is_some()
                || self.size.is_some()
                || self.lines.is_some()
                || self.vsync.is_some()
                || self.seed.is_some()
                || self.view.is_some()
                || self.time.is_some()
                || self.yaw.is_some()
                || self.start.is_some()
                || self.weapon.is_some()
                || self.bench.is_some()
                || self.hud
                || self.menu.is_some()
                || self.slot.is_some();
            return if others {
                Err(CliError::Usage(
                    "--textures cannot be combined with --screenshot, --size, --lines, --vsync, \
                     --seed, --view, --time, --yaw, --start, --weapon, --bench, --hud, --menu \
                     or --slot"
                        .to_owned(),
                ))
            } else {
                Ok(Command::Textures { path })
            };
        }
        let size = self.size.unwrap_or(DEFAULT_SIZE);
        let lines = self.lines.unwrap_or(DEFAULT_LINES);
        let seed = self.seed.unwrap_or(DEFAULT_SEED);
        match self.screenshot {
            Some(path) => {
                // A file has nothing to sync, no player to start and no frame rate to measure.
                let only_with_window = [
                    ("--vsync", self.vsync.is_some()),
                    ("--start", self.start.is_some()),
                    ("--bench", self.bench.is_some()),
                ];
                if let Some((option, _)) = only_with_window.iter().find(|(_, given)| *given) {
                    return Err(CliError::Usage(format!(
                        "{option} goes with the window, not with --screenshot"
                    )));
                }
                if self.slot.is_some() && self.menu.is_none() {
                    return Err(CliError::Usage("--slot goes with --menu".to_owned()));
                }
                if let Some(name) = &self.menu {
                    // The screen is drawn in place of a view, over no HUD, with no camera to turn.
                    let of_a_view = [
                        ("--view", self.view.is_some()),
                        ("--hud", self.hud),
                        ("--yaw", self.yaw.is_some()),
                    ];
                    if let Some((option, _)) = of_a_view.iter().find(|(_, given)| *given) {
                        return Err(CliError::Usage(format!(
                            "--menu takes the place of {option}: give one or the other"
                        )));
                    }
                    if self.slot.is_some() && name != "equipment" {
                        return Err(CliError::Usage(
                            "--slot goes with --menu equipment".to_owned(),
                        ));
                    }
                    return Ok(Command::Screenshot {
                        path,
                        shot: Shot {
                            time: self.time.unwrap_or(0.0),
                            weapon: self.weapon,
                            menu: Menu::named(name, self.slot),
                            ..Shot::new(size, lines, seed)
                        },
                    });
                }
                let view = self.view.unwrap_or_else(|| views::DEFAULT.to_owned());
                // These two are moments of the game in which the player acts on something, which only
                // a player facing it can: any other yaw would draw the plain ravine.
                let faced = match view.as_str() {
                    views::ITEM_GET => Some("the hatchet to take it"),
                    views::TALK => Some("the stranger to talk to him"),
                    _ => None,
                };
                if let Some(faced) = faced.filter(|_| self.yaw.is_some()) {
                    return Err(CliError::Usage(format!(
                        "--yaw does not apply to --view {view}: the player must face {faced}"
                    )));
                }
                Ok(Command::Screenshot {
                    path,
                    shot: Shot {
                        view,
                        time: self.time.unwrap_or(0.0),
                        yaw: self.yaw,
                        hud: self.hud,
                        weapon: self.weapon,
                        ..Shot::new(size, lines, seed)
                    },
                })
            }
            None => {
                let only_with_screenshot = [
                    ("--view", self.view.is_some()),
                    ("--time", self.time.is_some()),
                    ("--yaw", self.yaw.is_some()),
                    ("--hud", self.hud),
                    ("--menu", self.menu.is_some()),
                    ("--slot", self.slot.is_some()),
                ];
                if let Some((option, _)) = only_with_screenshot.iter().find(|(_, given)| *given) {
                    return Err(CliError::Usage(format!("{option} goes with --screenshot")));
                }
                Ok(Command::Window(WindowOptions {
                    size,
                    lines,
                    vsync: self.vsync.unwrap_or(true),
                    seed,
                    start: self.start.unwrap_or(DEFAULT_START),
                    title: self.start.is_none() && self.bench.is_none() && !self.viewer,
                    weapon: self.weapon,
                    bench: self.bench,
                    viewer: self.viewer,
                }))
            }
        }
    }
}

/// Logs to stderr: warnings and errors, and this crate's information, unless `RUST_LOG` says
/// otherwise. A logger set before (by a test) stays.
fn init_logging() {
    let _ = env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("warn,wgpu_hal=error,kf5=info"),
    )
    .try_init();
}

/// Runs the program with the arguments after its name and returns the exit code: 0 when it
/// succeeded or printed its usage on request, 1 for a runtime error (printed on stderr), 2 for a
/// usage error (printed on stderr with the usage).
pub fn run<I: IntoIterator<Item = String>>(args: I) -> u8 {
    init_logging();
    let command = match parse(args) {
        Ok(command) => command,
        Err(CliError::Help) => {
            print!("{}", usage());
            return 0;
        }
        Err(CliError::Usage(message)) => {
            eprintln!("error: {message}\n\n{}", usage());
            return 2;
        }
    };
    let result = match command {
        Command::Window(options) => app::run(options),
        Command::Screenshot { path, shot } => headless::screenshot(&path, &shot),
        Command::Textures { path } => headless::textures(&path, &mut std::io::stdout().lock()),
    };
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("error: {error:#}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(args: &[&str]) -> Result<Command, CliError> {
        parse(args.iter().map(|arg| (*arg).to_owned()))
    }

    fn window(size: (u32, u32), lines: u32, vsync: bool) -> Result<Command, CliError> {
        Ok(Command::Window(WindowOptions {
            size,
            lines,
            vsync,
            seed: 1,
            start: Start::Ravine,
            title: true,
            weapon: None,
            bench: None,
            viewer: false,
        }))
    }

    /// The window options a parsed window command holds.
    fn window_of(args: &[&str]) -> WindowOptions {
        match parse_args(args) {
            Ok(Command::Window(options)) => options,
            other => panic!("{args:?} should open the window, got {other:?}"),
        }
    }

    fn screenshot(path: &str, size: (u32, u32), lines: u32) -> Result<Command, CliError> {
        Ok(Command::Screenshot {
            path: PathBuf::from(path),
            shot: Shot::new(size, lines, 1),
        })
    }

    fn textures(path: &str) -> Result<Command, CliError> {
        Ok(Command::Textures {
            path: PathBuf::from(path),
        })
    }

    fn usage_error(args: &[&str]) -> String {
        match parse_args(args) {
            Err(CliError::Usage(message)) => message,
            other => panic!("{args:?} should be a usage error, got {other:?}"),
        }
    }

    /// The shot a parsed `--screenshot` command holds.
    fn shot_of(args: &[&str]) -> Shot {
        match parse_args(args) {
            Ok(Command::Screenshot { shot, .. }) => shot,
            other => panic!("{args:?} should be a screenshot, got {other:?}"),
        }
    }

    #[test]
    fn no_arguments_open_the_window_with_the_defaults() {
        assert_eq!(parse_args(&[]), window((1280, 720), 540, true));
    }

    #[test]
    fn the_window_takes_a_size_lines_and_v_sync() {
        assert_eq!(
            parse_args(&["--size", "800x600"]),
            window((800, 600), 540, true)
        );
        assert_eq!(
            parse_args(&["--lines", "270"]),
            window((1280, 720), 270, true)
        );
        assert_eq!(
            parse_args(&["--vsync", "off"]),
            window((1280, 720), 540, false)
        );
        assert_eq!(
            parse_args(&["--vsync", "on"]),
            window((1280, 720), 540, true)
        );
        assert_eq!(
            parse_args(&["--vsync", "off", "--lines", "1080", "--size", "1920x1080"]),
            window((1920, 1080), 1080, false)
        );
    }

    #[test]
    fn a_screenshot_takes_a_file_a_size_and_lines() {
        assert_eq!(
            parse_args(&["--screenshot", "out.png"]),
            screenshot("out.png", (1280, 720), 540)
        );
        assert_eq!(
            parse_args(&[
                "--screenshot",
                "out.png",
                "--size",
                "1920x1080",
                "--lines",
                "270"
            ]),
            screenshot("out.png", (1920, 1080), 270)
        );
        assert_eq!(
            parse_args(&[
                "--lines",
                "270",
                "--size",
                "640x360",
                "--screenshot",
                "a/b.png"
            ]),
            screenshot("a/b.png", (640, 360), 270),
            "the order does not matter"
        );
    }

    #[test]
    fn a_screenshot_draws_the_ravine_at_the_wake_up_unless_told_otherwise() {
        let shot = shot_of(&["--screenshot", "a.png"]);
        assert_eq!(shot.view, "ravine-start");
        assert_eq!((shot.seed, shot.time, shot.yaw), (1, 0.0, None));
    }

    #[test]
    fn a_screenshot_takes_a_view_a_time_a_yaw_and_a_seed() {
        let shot = shot_of(&[
            "--screenshot",
            "a.png",
            "--view",
            "forest-gate",
            "--time",
            "2.5",
            "--yaw",
            "-90",
            "--seed",
            "42",
        ]);
        assert_eq!(shot.view, "forest-gate");
        assert_eq!(shot.time, 2.5);
        assert_eq!(shot.yaw, Some(-90.0));
        assert_eq!(shot.seed, 42);
        for name in views::NAMES {
            assert_eq!(
                shot_of(&["--screenshot", "a.png", "--view", name]).view,
                name
            );
        }
    }

    #[test]
    fn viewer_opens_in_a_window_and_is_exclusive_with_other_modes() {
        assert!(!window_of(&[]).viewer);
        assert!(window_of(&["--viewer", "--seed", "3"]).viewer);
        for (flag, value) in [
            ("--textures", "a.png"),
            ("--screenshot", "a.png"),
            ("--bench", "1"),
        ] {
            assert!(usage_error(&[flag, value, "--viewer"]).contains("--viewer"));
        }
    }

    #[test]
    fn the_window_takes_a_seed() {
        assert_eq!(
            parse_args(&["--seed", "7"]),
            Ok(Command::Window(WindowOptions {
                seed: 7,
                ..window_of(&[])
            }))
        );
        assert_eq!(window_of(&["--seed", "0"]).seed, 0);
    }

    #[test]
    fn the_window_starts_in_the_ravine_unless_told_otherwise() {
        let options = window_of(&[]);
        assert_eq!((options.start, options.bench), (Start::Ravine, None));
        assert!(options.title, "with no --start the title shows first");
        for (name, start) in
            Start::NAMES
                .iter()
                .zip([Start::Ravine, Start::Stranger, Start::Forest, Start::Gate])
        {
            let options = window_of(&["--start", name]);
            assert_eq!(options.start, start, "{name}");
            assert!(!options.title, "--start {name} opens on the game");
        }
        // A bench session and the viewer are deaf to the title's keys: they open on the game.
        assert!(!window_of(&["--bench", "1"]).title, "a bench run");
        assert!(!window_of(&["--viewer"]).title, "the model viewer");
        assert_eq!(
            window_of(&["--start", "gate", "--start", "forest"]).start,
            Start::Forest,
            "the last of a repeated option wins"
        );
    }

    #[test]
    fn the_window_holds_the_starts_own_weapon_unless_told_another() {
        assert_eq!(window_of(&[]).weapon, None, "no weapon is given");
        assert_eq!(
            window_of(&["--weapon", "hatchet"]).weapon,
            Some(Weapon::Hatchet)
        );
        assert_eq!(window_of(&["--weapon", "maul"]).weapon, Some(Weapon::Maul));
        assert_eq!(
            window_of(&["--weapon", "maul", "--start", "forest"]),
            WindowOptions {
                weapon: Some(Weapon::Maul),
                start: Start::Forest,
                title: false,
                ..window_of(&[])
            }
        );
    }

    #[test]
    fn a_screenshot_takes_a_weapon_and_none_by_default() {
        assert_eq!(shot_of(&["--screenshot", "a.png"]).weapon, None);
        let shot = shot_of(&[
            "--screenshot",
            "a.png",
            "--view",
            "ravine-fight",
            "--weapon",
            "maul",
        ]);
        assert_eq!(
            (shot.view.as_str(), shot.weapon),
            ("ravine-fight", Some(Weapon::Maul))
        );
    }

    #[test]
    fn a_yaw_does_not_go_with_a_view_where_the_player_must_face_what_it_acts_on() {
        assert_eq!(
            usage_error(&["--screenshot", "a.png", "--view", "stranger", "--yaw", "90"]),
            "--yaw does not apply to --view stranger: the player must face the stranger to talk \
             to him"
        );
        let message =
            "--yaw does not apply to --view item-get: the player must face the hatchet to take it";
        for args in [
            &["--screenshot", "a.png", "--view", "item-get", "--yaw", "90"][..],
            &["--yaw", "0", "--view", "item-get", "--screenshot", "a.png"],
            &[
                "--screenshot",
                "a.png",
                "--yaw",
                "-30",
                "--hud",
                "--view",
                "forest-gate",
                "--view",
                "item-get",
            ],
        ] {
            assert_eq!(usage_error(args), message, "{args:?}");
        }
        // The other views take a yaw, the last view named is the one that counts, and the item
        // view takes the other options: a weapon is ignored there, not refused.
        let free = |name: &&str| ![views::ITEM_GET, views::TALK].contains(name);
        for name in views::NAMES.iter().copied().filter(free) {
            assert!(parse_args(&["--screenshot", "a.png", "--view", name, "--yaw", "90"]).is_ok());
        }
        assert!(
            parse_args(&[
                "--screenshot",
                "a.png",
                "--view",
                "item-get",
                "--view",
                "forest-gate",
                "--yaw",
                "90"
            ])
            .is_ok()
        );
        let shot = shot_of(&[
            "--screenshot",
            "a.png",
            "--view",
            "item-get",
            "--weapon",
            "maul",
            "--hud",
            "--time",
            "1.5",
        ]);
        assert_eq!(
            (
                shot.view.as_str(),
                shot.weapon,
                shot.hud,
                shot.time,
                shot.yaw
            ),
            ("item-get", Some(Weapon::Maul), true, 1.5, None)
        );
        assert!(usage().contains("it does not apply to --view item-get and --view stranger"));
    }

    #[test]
    fn a_bad_weapon_is_a_usage_error_that_names_the_weapons() {
        for args in [
            &["--weapon", "sword"][..],
            &["--weapon", "Maul"],
            &["--weapon", ""],
            &["--weapon"],
        ] {
            let message = usage_error(args);
            assert!(message.contains("--weapon"), "{message}");
        }
        let message = usage_error(&["--weapon", "sword"]);
        assert!(
            message.contains("hatchet, maul") && message.contains("'sword'"),
            "{message}"
        );
        assert!(usage().contains("--weapon NAME"));
        assert!(usage().contains("ravine-fight"));
        assert!(usage().contains("item-get"));
        assert!(usage_error(&["--textures", "t.png", "--weapon", "maul"]).contains("--weapon"));
    }

    #[test]
    fn the_window_takes_a_bench_time() {
        assert_eq!(window_of(&["--bench", "10"]).bench, Some(10.0));
        assert_eq!(window_of(&["--bench", "0.5"]).bench, Some(0.5));
        let options = window_of(&[
            "--bench", "1", "--start", "gate", "--size", "640x360", "--vsync", "off",
        ]);
        assert_eq!(
            options,
            WindowOptions {
                size: (640, 360),
                lines: 540,
                vsync: false,
                seed: 1,
                start: Start::Gate,
                title: false,
                weapon: None,
                bench: Some(1.0),
                viewer: false,
            }
        );
    }

    #[test]
    fn a_screenshot_has_no_hud_unless_asked() {
        assert!(!shot_of(&["--screenshot", "a.png"]).hud);
        assert!(shot_of(&["--screenshot", "a.png", "--hud"]).hud);
        assert!(
            shot_of(&["--hud", "--screenshot", "a.png", "--view", "forest-gate"]).hud,
            "the order does not matter"
        );
    }

    #[test]
    fn the_textures_command_takes_a_file() {
        assert_eq!(
            parse_args(&["--textures", "sheet.png"]),
            textures("sheet.png")
        );
        assert_eq!(
            parse_args(&["--textures", "a/b c.png"]),
            textures("a/b c.png")
        );
    }

    #[test]
    fn the_last_of_a_repeated_option_wins() {
        assert_eq!(
            parse_args(&["--size", "800x600", "--size", "640x480"]),
            window((640, 480), 540, true)
        );
        assert_eq!(
            parse_args(&["--screenshot", "a.png", "--screenshot", "b.png"]),
            screenshot("b.png", (1280, 720), 540)
        );
        assert_eq!(
            parse_args(&["--textures", "a.png", "--textures", "b.png"]),
            textures("b.png")
        );
        let shot = shot_of(&[
            "--screenshot",
            "a.png",
            "--view",
            "ravine-monster",
            "--view",
            "forest-clearing",
            "--seed",
            "3",
            "--seed",
            "4",
        ]);
        assert_eq!((shot.view.as_str(), shot.seed), ("forest-clearing", 4));
    }

    #[test]
    fn help_is_asked_with_either_flag() {
        assert_eq!(parse_args(&["--help"]), Err(CliError::Help));
        assert_eq!(parse_args(&["-h"]), Err(CliError::Help));
        assert_eq!(
            parse_args(&["--size", "800x600", "--help"]),
            Err(CliError::Help)
        );
    }

    #[test]
    fn an_unknown_option_is_a_usage_error() {
        assert_eq!(usage_error(&["--nope"]), "unknown option '--nope'");
        assert_eq!(usage_error(&["extra"]), "unknown option 'extra'");
        assert_eq!(usage_error(&["--fps", "1"]), "unknown option '--fps'");
        assert_eq!(
            usage_error(&["--size", "800x600", "--nope"]),
            "unknown option '--nope'"
        );
    }

    #[test]
    fn an_option_without_its_value_is_a_usage_error() {
        assert_eq!(
            usage_error(&["--size"]),
            "--size needs a size such as 1280x720"
        );
        assert_eq!(usage_error(&["--lines"]), "--lines needs a number");
        assert_eq!(usage_error(&["--vsync"]), "--vsync needs on or off");
        assert_eq!(
            usage_error(&["--screenshot"]),
            "--screenshot needs a file name"
        );
        assert_eq!(
            usage_error(&["--screenshot", ""]),
            "--screenshot needs a file name"
        );
        assert_eq!(usage_error(&["--textures"]), "--textures needs a file name");
        assert_eq!(
            usage_error(&["--textures", ""]),
            "--textures needs a file name"
        );
        assert_eq!(usage_error(&["--seed"]), "--seed needs a whole number");
        assert_eq!(usage_error(&["--view"]), "--view needs a view name");
        assert_eq!(
            usage_error(&["--time"]),
            "--time needs a number of seconds, 0 or more"
        );
        assert_eq!(usage_error(&["--yaw"]), "--yaw needs a number of degrees");
        assert_eq!(usage_error(&["--start"]), "--start needs a start name");
        assert_eq!(
            usage_error(&["--bench"]),
            "--bench needs a number of seconds above 0"
        );
    }

    #[test]
    fn a_bad_size_is_a_usage_error() {
        for bad in [
            "0x10",
            "10x0",
            "0x0",
            "8193x10",
            "10x8193",
            "10",
            "x10",
            "10x",
            "10x10x10",
            "-5x5",
            "5x-5",
            "1.5x2",
            "axb",
            "800X600",
            "800 x600",
            "",
            "1e3x5",
            "99999999999x5",
        ] {
            let message = usage_error(&["--size", bad]);
            assert!(
                message.starts_with("--size needs WxH with both from 1 to 8192"),
                "{bad:?}: {message}"
            );
            assert!(message.ends_with(&format!("got '{bad}'")), "{bad:?}");
        }
        assert_eq!(
            parse_args(&["--size", "8192x8192"]),
            window((8192, 8192), 540, true)
        );
        assert_eq!(parse_args(&["--size", "1x1"]), window((1, 1), 540, true));
    }

    #[test]
    fn a_bad_line_count_is_a_usage_error() {
        for bad in ["0", "8193", "-1", "1.5", "many", "", "99999999999"] {
            let message = usage_error(&["--lines", bad]);
            assert!(
                message.starts_with("--lines needs a whole number from 1 to 8192"),
                "{bad:?}: {message}"
            );
        }
        assert_eq!(parse_args(&["--lines", "1"]), window((1280, 720), 1, true));
        assert_eq!(
            parse_args(&["--lines", "8192"]),
            window((1280, 720), 8192, true)
        );
    }

    #[test]
    fn a_bad_v_sync_value_is_a_usage_error() {
        for bad in ["maybe", "ON", "true", "1", "", "off "] {
            assert_eq!(
                usage_error(&["--vsync", bad]),
                format!("--vsync needs on or off, got '{bad}'")
            );
        }
    }

    #[test]
    fn a_bad_seed_is_a_usage_error() {
        for bad in ["-1", "1.5", "one", "", "18446744073709551616", "0x10", "+"] {
            assert_eq!(
                usage_error(&["--seed", bad]),
                format!("--seed needs a whole number from 0, got '{bad}'")
            );
        }
        let most = u64::MAX.to_string();
        assert!(parse_args(&["--seed", &most]).is_ok());
    }

    #[test]
    fn a_view_must_be_one_of_the_named_ones_exactly() {
        for bad in [
            "nowhere",
            "",
            "Ravine-Start",
            "ravine",
            "ravine-start ",
            "forest",
        ] {
            let message = usage_error(&["--screenshot", "a.png", "--view", bad]);
            assert_eq!(
                message,
                format!(
                    "--view needs one of ravine-start, ravine-stranger, stranger, item-get, \
                     ravine-monster, ravine-fight, forest-clearing, forest-gate, got '{bad}'"
                )
            );
        }
    }

    #[test]
    fn a_start_must_be_one_of_the_four_names_exactly() {
        for bad in ["nowhere", "", "Ravine", "ravine ", "forest-gate", "monster"] {
            assert_eq!(
                usage_error(&["--start", bad]),
                format!("--start needs one of ravine, stranger, forest, gate, got '{bad}'")
            );
        }
    }

    #[test]
    fn a_bad_bench_time_is_a_usage_error() {
        for bad in [
            "0", "-1", "-0.5", "soon", "", "inf", "NaN", "-inf", "1,5", "0.0",
        ] {
            assert_eq!(
                usage_error(&["--bench", bad]),
                format!("--bench needs a number of seconds above 0, got '{bad}'")
            );
        }
        for good in ["0.1", "1", "10", "1e2", "600"] {
            assert!(parse_args(&["--bench", good]).is_ok(), "{good}");
        }
    }

    #[test]
    fn a_bad_time_or_yaw_is_a_usage_error() {
        for bad in ["-1", "-0.5", "soon", "", "inf", "NaN", "-inf"] {
            assert_eq!(
                usage_error(&["--screenshot", "a.png", "--time", bad]),
                format!("--time needs a number of seconds, 0 or more, got '{bad}'")
            );
        }
        for bad in ["north", "", "inf", "NaN", "-inf", "1,5"] {
            assert_eq!(
                usage_error(&["--screenshot", "a.png", "--yaw", bad]),
                format!("--yaw needs a number of degrees, got '{bad}'")
            );
        }
        // Any finite yaw turns the camera: a negative one, one past a whole turn, a fraction.
        for good in ["0", "-90", "450", "12.5", "1e2"] {
            assert!(parse_args(&["--screenshot", "a.png", "--yaw", good]).is_ok());
        }
        assert_eq!(shot_of(&["--screenshot", "a.png", "--time", "0"]).time, 0.0);
    }

    #[test]
    fn the_options_of_a_screenshot_do_not_go_with_the_window() {
        for (args, option) in [
            (&["--view", "forest-gate"][..], "--view"),
            (&["--time", "1"], "--time"),
            (&["--yaw", "90"], "--yaw"),
            (&["--yaw", "90", "--time", "1"], "--time"),
            (&["--hud"], "--hud"),
            (&["--start", "gate", "--hud"], "--hud"),
        ] {
            assert_eq!(
                usage_error(args),
                format!("{option} goes with --screenshot"),
                "{args:?}"
            );
        }
    }

    #[test]
    fn the_options_of_the_window_do_not_go_with_a_screenshot() {
        for (args, option) in [
            (&["--screenshot", "a.png", "--vsync", "off"][..], "--vsync"),
            (&["--vsync", "on", "--screenshot", "a.png"], "--vsync"),
            (&["--screenshot", "a.png", "--start", "gate"], "--start"),
            (&["--start", "forest", "--screenshot", "a.png"], "--start"),
            (&["--screenshot", "a.png", "--bench", "1"], "--bench"),
            (&["--bench", "5", "--screenshot", "a.png"], "--bench"),
        ] {
            assert_eq!(
                usage_error(args),
                format!("{option} goes with the window, not with --screenshot"),
                "{args:?}"
            );
        }
    }

    #[test]
    fn the_textures_do_not_go_with_the_options_of_the_other_commands() {
        let message = "--textures cannot be combined with --screenshot, --size, --lines, --vsync, \
                       --seed, --view, --time, --yaw, --start, --weapon, --bench, --hud, --menu \
                       or --slot";
        for args in [
            &["--textures", "t.png", "--screenshot", "s.png"][..],
            &["--screenshot", "s.png", "--textures", "t.png"],
            &["--textures", "t.png", "--size", "800x600"],
            &["--lines", "270", "--textures", "t.png"],
            &["--textures", "t.png", "--vsync", "off"],
            &["--textures", "t.png", "--seed", "2"],
            &["--textures", "t.png", "--view", "forest-gate"],
            &["--time", "1", "--textures", "t.png"],
            &["--textures", "t.png", "--yaw", "5"],
            &["--textures", "t.png", "--start", "gate"],
            &["--bench", "2", "--textures", "t.png"],
            &["--textures", "t.png", "--hud"],
            &["--textures", "t.png", "--menu", "equipment"],
            &["--slot", "legs", "--textures", "t.png"],
        ] {
            assert_eq!(usage_error(args), message, "{args:?}");
        }
    }

    #[test]
    fn a_screenshot_of_the_pause_menu_or_the_title_takes_a_time_and_no_slot() {
        for (name, menu) in [
            ("pause", Menu::Pause),
            ("title", Menu::Title),
            ("ending", Menu::Ending),
        ] {
            let shot = shot_of(&["--screenshot", "m.png", "--menu", name, "--time", "1.5"]);
            assert_eq!(
                shot,
                Shot {
                    time: 1.5,
                    menu: Some(menu),
                    ..Shot::new((1280, 720), 540, 1)
                }
            );
            assert_eq!(
                usage_error(&["--screenshot", "m.png", "--menu", name, "--slot", "head"]),
                "--slot goes with --menu equipment"
            );
            assert_eq!(
                usage_error(&[
                    "--screenshot",
                    "m.png",
                    "--menu",
                    name,
                    "--view",
                    "item-get"
                ]),
                "--menu takes the place of --view: give one or the other"
            );
        }
    }

    #[test]
    fn a_screenshot_of_the_equipment_screen_takes_a_slot_a_weapon_and_a_time() {
        let shot = shot_of(&["--screenshot", "e.png", "--menu", "equipment"]);
        assert_eq!(
            shot,
            Shot {
                menu: Some(Menu::Equipment { slot: Slot::Weapon }),
                ..Shot::new((1280, 720), 540, 1)
            }
        );
        for (name, slot) in SLOT_NAMES {
            let shot = shot_of(&[
                "--screenshot",
                "e.png",
                "--menu",
                "equipment",
                "--slot",
                name,
            ]);
            assert_eq!(shot.menu, Some(Menu::Equipment { slot }), "{name}");
        }
        let shot = shot_of(&[
            "--slot",
            "legs",
            "--weapon",
            "maul",
            "--time",
            "2.5",
            "--menu",
            "equipment",
            "--screenshot",
            "e.png",
            "--size",
            "960x720",
        ]);
        assert_eq!(shot.menu, Some(Menu::Equipment { slot: Slot::Legs }));
        assert_eq!(shot.weapon, Some(Weapon::Maul));
        assert_eq!((shot.time, shot.size), (2.5, (960, 720)));
    }

    #[test]
    fn the_menu_takes_the_place_of_a_view_a_hud_and_a_yaw() {
        for (args, option) in [
            (&["--view", "forest-gate"][..], "--view"),
            (&["--hud"], "--hud"),
            (&["--yaw", "90"], "--yaw"),
        ] {
            let mut all = vec!["--screenshot", "e.png", "--menu", "equipment"];
            all.extend_from_slice(args);
            assert_eq!(
                usage_error(&all),
                format!("--menu takes the place of {option}: give one or the other"),
                "{args:?}"
            );
        }
        assert_eq!(
            usage_error(&["--screenshot", "e.png", "--slot", "head"]),
            "--slot goes with --menu"
        );
        assert_eq!(
            usage_error(&["--menu", "equipment"]),
            "--menu goes with --screenshot"
        );
        assert_eq!(
            usage_error(&["--slot", "head"]),
            "--slot goes with --screenshot"
        );
    }

    #[test]
    fn only_the_four_menus_and_the_four_slots_parse() {
        for name in ["settings", "Title", "Equipment", ""] {
            assert_eq!(
                usage_error(&["--screenshot", "e.png", "--menu", name]),
                format!("--menu needs one of equipment, pause, title, ending, got '{name}'")
            );
        }
        for name in ["feet", "Weapon", "arms"] {
            assert_eq!(
                usage_error(&[
                    "--screenshot",
                    "e.png",
                    "--menu",
                    "equipment",
                    "--slot",
                    name
                ]),
                format!("--slot needs one of weapon, head, body, legs, got '{name}'")
            );
        }
        assert_eq!(usage_error(&["--menu"]), "--menu needs a screen name");
        assert_eq!(usage_error(&["--slot"]), "--slot needs a slot name");
    }

    #[test]
    fn the_usage_names_the_program_and_every_option() {
        let text = usage();
        assert!(text.starts_with("Usage: kf5 [options]\n"));
        for option in [
            "--screenshot",
            "--textures",
            "--size",
            "--lines",
            "--vsync",
            "--view",
            "--time",
            "--yaw",
            "--seed",
            "--hud",
            "--menu",
            "--slot",
            "--start",
            "--bench",
            "-h, --help",
        ] {
            assert!(text.contains(option), "{option}");
        }
        assert!(text.contains("equipment") && text.contains("weapon, head, body, legs"));
        assert!(text.contains("it does not go with --view, --hud or --yaw"));
        for name in views::NAMES.iter().chain(Start::NAMES.iter()) {
            assert!(text.contains(name), "{name}");
        }
        assert!(text.contains("default ravine"));
        assert!(text.contains("default 1280x720") && text.contains("default 540"));
        assert!(text.contains("1 to 8192"));
    }

    #[test]
    fn the_exit_code_of_help_and_of_a_usage_error_follows_the_rules() {
        assert_eq!(run(["--help".to_owned()]), 0);
        assert_eq!(run(["-h".to_owned()]), 0);
        assert_eq!(run(["--nope".to_owned()]), 2);
        assert_eq!(run(["--size".to_owned(), "0x0".to_owned()]), 2);
        assert_eq!(
            run([
                "--screenshot".to_owned(),
                "a.png".to_owned(),
                "--vsync".to_owned(),
                "on".to_owned()
            ]),
            2
        );
        assert_eq!(run(["--textures".to_owned()]), 2);
        assert_eq!(
            run([
                "--textures".to_owned(),
                "t.png".to_owned(),
                "--screenshot".to_owned(),
                "s.png".to_owned()
            ]),
            2
        );
        assert_eq!(
            run([
                "--screenshot".to_owned(),
                "a.png".to_owned(),
                "--view".to_owned(),
                "nowhere".to_owned()
            ]),
            2
        );
        assert_eq!(run(["--start".to_owned(), "nowhere".to_owned()]), 2);
        assert_eq!(run(["--bench".to_owned(), "0".to_owned()]), 2);
        assert_eq!(run(["--hud".to_owned()]), 2);
        assert_eq!(
            run([
                "--screenshot".to_owned(),
                "a.png".to_owned(),
                "--view".to_owned(),
                "item-get".to_owned(),
                "--yaw".to_owned(),
                "90".to_owned()
            ]),
            2
        );
    }
}
