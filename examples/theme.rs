//! Validate a theme with the app's parser and print the App API payload.
use std::{env, fs::File, io::Read, process::ExitCode};
use violetsky::theme::{Theme, MAX_BYTES};

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let Some(path) = args.next().filter(|_| args.next().is_none()) else {
        eprintln!("Usage: cargo run --example theme -- path/to/file.theme");
        return ExitCode::FAILURE;
    };
    let mut bytes = Vec::new();
    if let Err(e) =
        File::open(path).and_then(|f| f.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
    {
        eprintln!("Cannot read theme: {e}");
        return ExitCode::FAILURE;
    }
    match Theme::decode(&bytes) {
        Ok(theme) => {
            let compact = serde_json::to_vec(&theme).expect("serializable theme");
            for b in compact {
                print!("{b:02x}");
            }
            println!();
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", e.0);
            ExitCode::FAILURE
        }
    }
}
