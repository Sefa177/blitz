use std::process::ExitCode;

const USAGE: &str = "usage: blitz [--version | --help]";

fn run(arg: Option<&str>) -> Result<String, String> {
    match arg {
        Some("-V" | "--version") => Ok(format!("blitz {}", blitz_core::VERSION)),
        None | Some("-h" | "--help") => Ok(USAGE.into()),
        Some(other) => Err(format!("unknown argument: {other}\n{USAGE}")),
    }
}

fn main() -> ExitCode {
    let arg = std::env::args_os()
        .nth(1)
        .map(|a| a.to_string_lossy().into_owned());
    match run(arg.as_deref()) {
        Ok(out) => {
            println!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::run;

    #[test]
    fn args() {
        assert!(run(Some("--version")).unwrap().starts_with("blitz "));
        assert!(run(None).is_ok());
        assert!(run(Some("--nope")).is_err());
    }
}
