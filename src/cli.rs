//! The command line: the options, the usage text and the exit codes. `src/main.rs` only calls
//! [`run`], so the tests call the parsing directly.

use std::path::PathBuf;

use crate::app::{self, WindowOptions};
use crate::headless;
use crate::render::MAX_SIZE;

/// The size of the window and of a screenshot when `--size` is not given.
const DEFAULT_SIZE: (u32, u32) = (1280, 720);
/// The lines of the 3D picture when `--lines` is not given.
const DEFAULT_LINES: u32 = 540;

#[derive(Debug, PartialEq, Eq)]
enum Command {
    /// Open the window.
    Window(WindowOptions),
    /// Draw the view without a window, write it as a picture and exit.
    Screenshot {
        path: PathBuf,
        size: (u32, u32),
        lines: u32,
    },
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
         \x20 --screenshot F  draw the view without a window, write it to the PNG file F and exit (needs a GPU)\n\
         \x20 --textures F    paint every texture, write the sheet of them to the PNG file F, name them on stdout and exit (no window, no GPU)\n\
         \x20 --size WxH      the window's first size, or the --screenshot picture's size, each side from 1 to {MAX_SIZE} (default {}x{})\n\
         \x20 --lines N       the lines of the 3D picture, 1 to {MAX_SIZE} (default {DEFAULT_LINES}): it has the window's shape and is enlarged to fill it\n\
         \x20 --vsync on|off  wait for the display's refresh in the window (default on)\n\
         \x20 -h, --help      print this text\n",
        DEFAULT_SIZE.0, DEFAULT_SIZE.1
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

fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Command, CliError> {
    let mut screenshot = None;
    let mut textures = None;
    let mut size = None;
    let mut lines = None;
    let mut vsync = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Err(CliError::Help),
            "--screenshot" => screenshot = Some(file_name(&mut args, "--screenshot")?),
            "--textures" => textures = Some(file_name(&mut args, "--textures")?),
            "--size" => {
                let text = value(&mut args, "--size", "a size such as 1280x720")?;
                size = Some(parse_size(&text).ok_or_else(|| {
                    CliError::Usage(format!(
                        "--size needs WxH with both from 1 to {MAX_SIZE}, got '{text}'"
                    ))
                })?);
            }
            "--lines" => {
                let text = value(&mut args, "--lines", "a number")?;
                lines = Some(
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
                vsync = Some(match text.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => {
                        return Err(CliError::Usage(format!(
                            "--vsync needs on or off, got '{text}'"
                        )));
                    }
                });
            }
            other => return Err(CliError::Usage(format!("unknown option '{other}'"))),
        }
    }

    if let Some(path) = textures {
        // The sheet has a size of its own and nothing to sync, so no option of the other two
        // commands applies.
        return if screenshot.is_some() || size.is_some() || lines.is_some() || vsync.is_some() {
            Err(CliError::Usage(
                "--textures cannot be combined with --screenshot, --size, --lines or --vsync"
                    .to_owned(),
            ))
        } else {
            Ok(Command::Textures { path })
        };
    }
    let size = size.unwrap_or(DEFAULT_SIZE);
    let lines = lines.unwrap_or(DEFAULT_LINES);
    match screenshot {
        Some(_) if vsync.is_some() => Err(CliError::Usage(
            "--vsync goes with the window, not with --screenshot".to_owned(),
        )),
        Some(path) => Ok(Command::Screenshot { path, size, lines }),
        None => Ok(Command::Window(WindowOptions {
            size,
            lines,
            vsync: vsync.unwrap_or(true),
        })),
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
        Command::Screenshot { path, size, lines } => headless::screenshot(&path, size, lines),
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
        Ok(Command::Window(WindowOptions { size, lines, vsync }))
    }

    fn screenshot(path: &str, size: (u32, u32), lines: u32) -> Result<Command, CliError> {
        Ok(Command::Screenshot {
            path: PathBuf::from(path),
            size,
            lines,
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
        assert_eq!(usage_error(&["--seed", "1"]), "unknown option '--seed'");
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
    fn v_sync_does_not_go_with_a_screenshot() {
        assert_eq!(
            usage_error(&["--screenshot", "a.png", "--vsync", "off"]),
            "--vsync goes with the window, not with --screenshot"
        );
        assert_eq!(
            usage_error(&["--vsync", "on", "--screenshot", "a.png"]),
            "--vsync goes with the window, not with --screenshot"
        );
    }

    #[test]
    fn the_textures_do_not_go_with_a_screenshot_or_the_options_of_the_window() {
        let message = "--textures cannot be combined with --screenshot, --size, --lines or --vsync";
        for args in [
            &["--textures", "t.png", "--screenshot", "s.png"][..],
            &["--screenshot", "s.png", "--textures", "t.png"],
            &["--textures", "t.png", "--size", "800x600"],
            &["--lines", "270", "--textures", "t.png"],
            &["--textures", "t.png", "--vsync", "off"],
        ] {
            assert_eq!(usage_error(args), message, "{args:?}");
        }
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
            "-h, --help",
        ] {
            assert!(text.contains(option), "{option}");
        }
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
    }
}
