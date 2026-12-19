//! Offline level and model packager. See docs/cook.md.
#[path = "cook/tool.rs"]
mod tool;
fn main() -> std::process::ExitCode {
    match tool::run(std::env::args_os().skip(1)) {
        Ok(summary) => {
            println!("{summary}");
            std::process::ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("cook: {message}\nUse --help for options.");
            std::process::ExitCode::FAILURE
        }
    }
}
