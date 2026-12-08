//! terminal-themes — inspect/edit terminal theme files.
use std::env;
use std::path::Path;
use std::process::ExitCode;

fn usage() -> ! {
    eprintln!("usage:");
    eprintln!("  terminal-themes info <file>");
    eprintln!("  terminal-themes get <file> <key>           key may be 'section.key'");
    eprintln!("  terminal-themes set <file> <key> <value>   prints rewritten file to stdout");
    eprintln!("  terminal-themes list <file>");
    std::process::exit(2);
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() < 2 {
        usage();
    }
    let path = Path::new(&args[1]);
    let mut theme = match terminal_themes::Theme::load(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("terminal-themes: {e}");
            return ExitCode::FAILURE;
        }
    };
    match args[0].as_str() {
        "info" => {
            println!(
                "format={:?} entries={}",
                theme.format,
                theme.entries().len()
            );
        }
        "get" => {
            let key = args.get(2).map(String::as_str).unwrap_or("");
            match theme.get(key) {
                Ok(v) => println!("{v}"),
                Err(e) => {
                    eprintln!("terminal-themes: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
        "set" => {
            let key = args.get(2).map(String::as_str).unwrap_or("");
            let value = args.get(3).map(String::as_str).unwrap_or("");
            match theme.set(key, value) {
                Ok(rendered) => print!("{rendered}"),
                Err(e) => {
                    eprintln!("terminal-themes: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
        "list" => {
            for (sec, k, v) in theme.entries() {
                match sec {
                    Some(s) => println!("[{s}] {k} = {v}"),
                    None => println!("{k} {v}"),
                }
            }
        }
        _ => usage(),
    }
    ExitCode::SUCCESS
}
