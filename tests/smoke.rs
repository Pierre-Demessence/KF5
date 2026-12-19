//! Starts the real binary: its exit codes, and its window. The window tests need a desktop session
//! and a GPU adapter, and skip, with a message, on a machine that has none.

mod common;

use std::process::Command;

use common::{BINARY, missing_backend, run, stderr, stdout};

#[test]
fn help_prints_the_usage_and_exits_0() {
    for flag in ["--help", "-h"] {
        let output = run(&[flag]);
        assert_eq!(output.status.code(), Some(0), "{flag}");
        let text = stdout(&output);
        assert!(text.starts_with("Usage: kf5 [options]"), "{text}");
        for option in [
            "--screenshot",
            "--viewer",
            "--textures",
            "--size",
            "--lines",
            "--vsync",
            "--hud",
            "--start",
            "--bench",
        ] {
            assert!(text.contains(option), "{flag}: {option}");
        }
    }
}

#[test]
fn an_unknown_option_exits_2_with_the_message_and_the_usage() {
    let output = run(&["--nope"]);
    assert_eq!(output.status.code(), Some(2));
    let text = stderr(&output);
    assert!(text.contains("error: unknown option '--nope'"), "{text}");
    assert!(text.contains("Usage: kf5 [options]"), "{text}");
}

#[test]
fn a_bad_option_value_exits_2_with_the_usage_and_opens_nothing() {
    let cases: [(&[&str], &str); 27] = [
        (&["--size"], "--size needs"),
        (&["--size", "0x10"], "--size needs WxH"),
        (&["--size", "8193x10"], "--size needs WxH"),
        (&["--size", "10x8193"], "--size needs WxH"),
        (&["--size", "1280"], "--size needs WxH"),
        (&["--size", "axb"], "--size needs WxH"),
        (&["--size", "-5x5"], "--size needs WxH"),
        (&["--lines"], "--lines needs"),
        (&["--lines", "0"], "--lines needs a whole number"),
        (&["--lines", "8193"], "--lines needs a whole number"),
        (&["--lines", "-1"], "--lines needs a whole number"),
        (&["--lines", "1.5"], "--lines needs a whole number"),
        (&["--lines", "many"], "--lines needs a whole number"),
        (&["--vsync"], "--vsync needs"),
        (&["--vsync", "maybe"], "--vsync needs on or off"),
        (&["--vsync", "ON"], "--vsync needs on or off"),
        (&["--screenshot"], "--screenshot needs"),
        (
            &["--screenshot", "never.png", "--vsync", "off"],
            "--vsync goes with the window",
        ),
        (
            &["--screenshot", "never.png", "--lines", "x"],
            "--lines needs",
        ),
        (&["--start"], "--start needs"),
        (&["--bench"], "--bench needs"),
        (
            &["--bench", "0"],
            "--bench needs a number of seconds above 0",
        ),
        (
            &["--bench", "-2"],
            "--bench needs a number of seconds above 0",
        ),
        (&["--hud"], "--hud goes with --screenshot"),
        (
            &["--screenshot", "never.png", "--start", "gate"],
            "--start goes with the window",
        ),
        (
            &["--screenshot", "never.png", "--bench", "1"],
            "--bench goes with the window",
        ),
        (&["stray"], "unknown option 'stray'"),
    ];
    for (args, message) in cases {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let text = stderr(&output);
        assert!(text.contains("error: "), "{args:?}: {text}");
        assert!(text.contains(message), "{args:?}: {text}");
        assert!(text.contains("Usage: kf5 [options]"), "{args:?}: {text}");
    }
    assert!(
        !std::path::Path::new("never.png").exists(),
        "a usage error draws nothing"
    );
}

#[test]
fn a_bad_start_exits_2_with_the_names_and_opens_no_window() {
    for bad in ["nowhere", "", "Ravine", "forest-gate"] {
        let output = run(&["--start", bad]);
        assert_eq!(output.status.code(), Some(2), "{bad:?}");
        assert!(output.stdout.is_empty(), "{bad:?}: nothing is printed");
        let text = stderr(&output);
        assert!(
            text.contains(&format!(
                "error: --start needs one of ravine, stranger, forest, gate, got '{bad}'"
            )),
            "{bad:?}: {text}"
        );
        assert!(text.contains("Usage: kf5 [options]"), "{bad:?}: {text}");
    }
}

#[test]
fn no_adapter_exits_1_with_its_message_for_a_screenshot() {
    let path = std::env::temp_dir().join(format!("kf5-no-adapter-{}.png", std::process::id()));
    let output = Command::new(BINARY)
        .env("WGPU_BACKEND", missing_backend())
        .arg("--screenshot")
        .arg(&path)
        .output()
        .expect("the binary starts");
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("error: no GPU adapter found"),
        "{}",
        stderr(&output)
    );
    assert!(!path.exists(), "nothing is written without a picture");
}

#[test]
fn no_adapter_exits_1_with_its_message_for_the_window() {
    let _gpu = common::gpu_lock();
    let output = Command::new(BINARY)
        .env("WGPU_BACKEND", missing_backend())
        .output()
        .expect("the binary starts");
    let text = stderr(&output);
    if is_missing_desktop(&text) {
        eprintln!("skipped: no desktop session ({text})");
        return;
    }
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(text.contains("error: no GPU adapter found"), "{text}");
}

/// Whether the program's message says that no window could be made at all.
fn is_missing_desktop(stderr: &str) -> bool {
    stderr.contains("could not start the event loop")
        || stderr.contains("could not open the window")
}

fn has_adapter() -> bool {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).is_ok()
}

/// A `--bench` run of a second, which starts its window out of sight and ends by itself: it prints
/// the one line of what it measured on stdout and exits 0. It skips, with a message, without a
/// desktop session or a GPU adapter. The wait is long: the window starts slowly while the machine
/// is busy.
#[test]
fn a_bench_run_prints_its_one_line_and_exits_0() {
    use std::fs::File;
    use std::time::{Duration, Instant};

    let _gpu = common::gpu_lock();
    if !has_adapter() {
        eprintln!("skipped: no GPU adapter");
        return;
    }
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let out_path = folder.join(format!("kf5-bench-{}.out", std::process::id()));
    let log_path = folder.join(format!("kf5-bench-{}.log", std::process::id()));
    let mut child = Command::new(BINARY)
        .args(["--bench", "1", "--start", "gate", "--size", "640x360"])
        .env(kf5::app::OFFSCREEN_VARIABLE, "1")
        .stdout(File::create(&out_path).expect("a file for the program's line"))
        .stderr(File::create(&log_path).expect("a file for the program's messages"))
        .spawn()
        .expect("the binary starts");
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().expect("the program's status") {
            break Some(status);
        }
        if Instant::now() >= deadline {
            child.kill().expect("the stuck program is stopped");
            child.wait().expect("the stopped program's status");
            break None;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let printed = std::fs::read_to_string(&out_path).unwrap_or_default();
    let messages = std::fs::read_to_string(&log_path).unwrap_or_default();
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_file(&log_path);

    let status = status
        .unwrap_or_else(|| panic!("a bench of one second did not end within 60 s: {messages}"));
    if status.code() == Some(1) && is_missing_desktop(&messages) {
        eprintln!("skipped: no desktop session ({messages})");
        return;
    }
    assert_eq!(status.code(), Some(0), "{messages}");
    assert_eq!(
        printed.lines().count(),
        1,
        "one line on stdout: {printed:?}"
    );
    let line = printed.trim_end();
    assert!(
        line.starts_with("bench: gate, 640x360, V-Sync on, 540 lines: ready in "),
        "the line names the options: {line}"
    );
    // "...; 61 frames in 1.00 s = 60.9 FPS (slowest frame 17.9 ms)": the frames were counted.
    let measure = line
        .split_once("; ")
        .expect("the measure follows the options")
        .1;
    let frames: u64 = measure
        .split(' ')
        .next()
        .and_then(|count| count.parse().ok())
        .unwrap_or(0);
    assert!(frames > 0, "no frame was counted: {line}");
    assert!(
        measure.contains(" frames in ")
            && measure.contains(" s = ")
            && measure.ends_with(" ms)")
            && measure.contains(" FPS (slowest frame "),
        "{line}"
    );
}

/// Starts the window with `args`, out of sight (off every screen, without the focus), closes it
/// the way the close button does (`CloseMainWindow`, a message to this window alone: no key, click
/// or cursor move) and checks that the program exits with code 0. It skips only without a desktop
/// session or a GPU adapter. The waits are long: the window starts slowly while the machine is
/// busy, and a close request that arrives before the program serves its window is asked again.
#[cfg(windows)]
fn open_and_close_window(tag: &str, args: &[&str]) {
    use std::fs::File;
    use std::process::Stdio;

    // The exit codes of the script: 0 the program exited after the request, 100 it exited before
    // a window showed, 101 no window showed in time, 102 the window did not close in time.
    // The window is found by its title: winit's own message window, untitled and unseen, can be
    // the process's main window until the game's opens.
    const SCRIPT: &str = r#"
        $process = Get-Process -Id ([int]$env:KF5_PID) -ErrorAction SilentlyContinue
        if (-not $process) { exit 100 }
        for ($i = 0; $i -lt 300 -and $process.MainWindowTitle -notlike 'KF5 *' -and -not $process.HasExited; $i++) {
            Start-Sleep -Milliseconds 100
            $process.Refresh()
        }
        if ($process.HasExited) { exit 100 }
        if ($process.MainWindowTitle -notlike 'KF5 *') { exit 101 }
        # Let some frames draw first.
        Start-Sleep -Milliseconds 1000
        for ($i = 0; $i -lt 60 -and -not $process.HasExited; $i++) {
            $null = $process.CloseMainWindow()
            $null = $process.WaitForExit(500)
        }
        if (-not $process.HasExited) { exit 102 }
        exit 0
    "#;

    let _gpu = common::gpu_lock();
    if !has_adapter() {
        eprintln!("skipped: no GPU adapter");
        return;
    }
    let log_path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("kf5-window-{}-{tag}.log", std::process::id()));
    let mut child = Command::new(BINARY)
        .args(args)
        .env(kf5::app::OFFSCREEN_VARIABLE, "1")
        .stdout(Stdio::null())
        .stderr(File::create(&log_path).expect("a file for the program's messages"))
        .spawn()
        .expect("the binary starts");
    let script = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("KF5_PID", child.id().to_string())
        .status()
        .expect("PowerShell starts")
        .code()
        .expect("PowerShell exits normally");
    if script == 101 || script == 102 {
        child.kill().expect("the stuck program is stopped");
    }
    let status = child.wait().expect("the program's status");
    let messages = std::fs::read_to_string(&log_path).unwrap_or_default();
    let _ = std::fs::remove_file(&log_path);
    match script {
        0 => assert_eq!(status.code(), Some(0), "closing the window: {messages}"),
        100 if is_missing_desktop(&messages) => {
            eprintln!("skipped: no desktop session ({messages})");
        }
        100 => panic!("the program exited with {status} before its window showed: {messages}"),
        101 => panic!("no window showed within 30 s: {messages}"),
        102 => panic!("the window did not close within 30 s: {messages}"),
        other => panic!("the script ended with {other}"),
    }
}

#[cfg(windows)]
#[test]
fn closing_the_viewer_exits_0() {
    open_and_close_window("viewer", &["--viewer"]);
}

#[cfg(windows)]
#[test]
fn closing_the_window_exits_0() {
    open_and_close_window("default", &[]);
}

#[cfg(windows)]
#[test]
fn closing_a_window_with_its_options_exits_0() {
    open_and_close_window(
        "options",
        &["--size", "800x500", "--lines", "270", "--vsync", "off"],
    );
}
