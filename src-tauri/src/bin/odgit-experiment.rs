use std::env;
use std::path::PathBuf;
use std::process::exit;

fn main() {
    let mut share = None;
    let mut role = None;
    let mut phase = None;
    let mut git = None;
    let mut home = None;
    let mut username = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        let Some(value) = args.next() else {
            eprintln!("参数不对");
            exit(2);
        };
        match arg.as_str() {
            "--share" => share = Some(value),
            "--role" => role = Some(value),
            "--phase" => phase = Some(value),
            "--git" => git = Some(value),
            "--home" => home = Some(value),
            "--username" => username = Some(value),
            _ => {
                eprintln!("参数不对");
                exit(2);
            }
        }
    }
    let Some(share) = share else {
        eprintln!("缺少 --share");
        exit(2);
    };
    let Some(role) = role else {
        eprintln!("缺少 --role");
        exit(2);
    };
    let Some(phase) = phase else {
        eprintln!("缺少 --phase");
        exit(2);
    };
    let Some(git) = git else {
        eprintln!("缺少 --git");
        exit(2);
    };
    let home = home
        .map(PathBuf::from)
        .unwrap_or_else(odgit::experiment::default_home);
    let username = username.unwrap_or_else(odgit::experiment::default_username);
    match odgit::experiment::run(&odgit::experiment::Run {
        git_bin: PathBuf::from(git),
        share: PathBuf::from(share),
        home,
        role,
        phase,
        username,
    }) {
        Ok(message) => println!("{message}"),
        Err(err) => {
            eprintln!("{err}");
            exit(1);
        }
    }
}
