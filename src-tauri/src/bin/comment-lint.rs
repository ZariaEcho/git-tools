use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::exit;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = if args.is_empty() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        odgit::commentlint::scan_product(&manifest)
    } else {
        let text = match fs::read_to_string(&args[0]) {
            Ok(text) => text,
            Err(err) => {
                eprintln!("{err}");
                exit(2);
            }
        };
        odgit::commentlint::scan_text(&args[0], &text)
    };
    if let Err(err) = result {
        eprintln!("{err}");
        exit(1);
    }
}
