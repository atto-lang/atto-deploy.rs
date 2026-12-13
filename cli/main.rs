use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        println!("atto-deploy (Rust scaffold; planning and apply unavailable)\nUse the existing reference workflow for experimental planning.");
        return ExitCode::SUCCESS;
    }
    if args.len() == 1 && args[0] == "--version" {
        println!("atto-deploy {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    eprintln!("Rust deployment commands are not implemented; no action taken.");
    ExitCode::from(2)
}
