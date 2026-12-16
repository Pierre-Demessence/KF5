use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(kf5::cli::run(std::env::args().skip(1)))
}
