use maccy::ipc::Profile;
use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

const USAGE: &str = "Maccy.Cli get [selected|NUMBER|ID] | select NUMBER|ID | delete NUMBER|ID | clear [--all] | capture [pause|resume|skip-next]";

fn valid(args: &[String]) -> bool {
    if args
        .iter()
        .any(|a| a.is_empty() || a.len() > 40 || a.chars().any(char::is_whitespace))
    {
        return false;
    }
    match args {
        [cmd] => matches!(cmd.as_str(), "get" | "clear" | "capture"),
        [cmd, value] => match cmd.as_str() {
            "get" | "select" | "delete" => true,
            "clear" => value == "--all",
            "capture" => matches!(value.as_str(), "pause" | "resume" | "skip-next"),
            _ => false,
        },
        _ => false,
    }
}

fn run(args: &[String]) -> io::Result<ExitCode> {
    if args.is_empty() || args == ["--help"] {
        writeln!(io::stdout(), "{USAGE}")?;
        return Ok(ExitCode::SUCCESS);
    }
    if !valid(args) {
        writeln!(io::stderr(), "{USAGE}")?;
        return Ok(ExitCode::from(2));
    }
    let response = Profile::current()?.request(&args.join(" "), true)?;
    if let Some(json) = response.strip_prefix("OK\n") {
        writeln!(io::stdout().lock(), "{json}")?;
        return Ok(ExitCode::SUCCESS);
    }
    let error = response
        .strip_prefix("ERROR\n")
        .unwrap_or("Invalid response from Maccy.");
    writeln!(io::stderr(), "{error}")?;
    Ok(ExitCode::FAILURE)
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    run(&args).unwrap_or_else(|error| {
        let _ = writeln!(io::stderr(), "{error}");
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_before_connecting_or_starting_maccy() {
        let check = |args: &[&str]| valid(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for cmd in ["capture", "get", "clear"] {
            assert!(check(&[cmd]));
        }
        for action in ["resume", "pause", "skip-next"] {
            assert!(check(&["capture", action]));
        }
        assert!(check(&["clear", "--all"]));
        assert!(check(&["select", "1"]));
        assert!(check(&["get", "selected"]));
        assert!(!check(&["open"]));
        assert!(!check(&["delete"]));
        assert!(!check(&["clear", "all"]));
        assert!(!check(&["get", "1\nclear"]));
        assert!(!check(&["capture", "skip"]));
        assert!(!check(&["capture", "pause", "resume"]));
    }
}
