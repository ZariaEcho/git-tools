use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Rust,
    Ps1,
    Toml,
}

pub fn scan_product(manifest: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    collect(&manifest.join("src"), "rs", &mut files);
    collect(&manifest.join("tests"), "rs", &mut files);
    push_file(&manifest.join("build.rs"), &mut files);
    push_file(&manifest.join("Cargo.toml"), &mut files);
    if let Some(parent) = manifest.parent() {
        collect(&parent.join("scripts"), "ps1", &mut files);
    }
    files.sort();
    let mut errors = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).map_err(|err| err.to_string())?;
        if let Err(err) = scan_text(&file.to_string_lossy(), &text) {
            errors.push(err);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

pub fn scan_text(name: &str, text: &str) -> Result<(), String> {
    let kind = kind_of(name);
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let mut line = 1usize;
    if chars.first() == Some(&'\u{feff}') {
        i = 1;
    }
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if kind == Kind::Rust {
            if let Some(end) = raw_end(&chars, i) {
                bump(&chars, i, end, &mut line);
                i = end;
                continue;
            }
            if let Some(end) = byte_string(&chars, i) {
                bump(&chars, i, end, &mut line);
                i = end;
                continue;
            }
            if c == '"' {
                let end = skip_escaped(&chars, i, '"', '\\');
                bump(&chars, i, end, &mut line);
                i = end;
                continue;
            }
            if c == '\'' {
                if let Some(end) = skip_char(&chars, i) {
                    i = end;
                    continue;
                }
                i += 1;
                continue;
            }
            if c == '/' && peek(&chars, i) == Some('/') {
                return Err(hit(name, line, &two_slash()));
            }
            if c == '/' && peek(&chars, i) == Some('*') {
                return Err(hit(name, line, &slash_star()));
            }
            if c == '#' && matches!(peek(&chars, i), Some('[') | Some('!')) {
                i += 1;
                continue;
            }
            if c == '#' {
                return Err(hit(name, line, &hash_mark()));
            }
            i += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            let end = if kind == Kind::Ps1 {
                skip_ps(&chars, i)
            } else if c == '"' {
                skip_escaped(&chars, i, '"', '\\')
            } else {
                skip_escaped(&chars, i, '\'', '\0')
            };
            bump(&chars, i, end, &mut line);
            i = end;
            continue;
        }
        if c == '/' && peek(&chars, i) == Some('/') {
            return Err(hit(name, line, &two_slash()));
        }
        if c == '/' && peek(&chars, i) == Some('*') {
            return Err(hit(name, line, &slash_star()));
        }
        if c == '<' && peek(&chars, i) == Some('#') {
            return Err(hit(name, line, &hash_mark()));
        }
        if c == '#' {
            return Err(hit(name, line, &hash_mark()));
        }
        i += 1;
    }
    Ok(())
}

fn kind_of(name: &str) -> Kind {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let ext = file.rsplit('.').next().unwrap_or("");
    match ext {
        "rs" => Kind::Rust,
        "ps1" | "psm1" => Kind::Ps1,
        _ => Kind::Toml,
    }
}

fn collect(dir: &Path, ext: &str, files: &mut Vec<PathBuf>) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, ext, files);
        } else if path.extension().and_then(|e| e.to_str()) == Some(ext) {
            files.push(path);
        }
    }
}

fn push_file(path: &Path, files: &mut Vec<PathBuf>) {
    if path.is_file() {
        files.push(path.to_path_buf());
    }
}

fn boundary(chars: &[char], i: usize) -> bool {
    if i == 0 {
        return true;
    }
    let prev = chars[i - 1];
    !(prev.is_ascii_alphanumeric() || prev == '_')
}

fn raw_end(chars: &[char], i: usize) -> Option<usize> {
    if !boundary(chars, i) {
        return None;
    }
    let mut j = i;
    if chars[j] == 'b' {
        j += 1;
        if j >= chars.len() || chars[j] != 'r' {
            return None;
        }
        j += 1;
    } else if chars[j] == 'r' {
        j += 1;
    } else {
        return None;
    }
    let mut hashes = 0usize;
    while j < chars.len() && chars[j] == '#' {
        hashes += 1;
        j += 1;
    }
    if j >= chars.len() || chars[j] != '"' {
        return None;
    }
    j += 1;
    while j < chars.len() {
        if chars[j] == '"' {
            let mut k = 0usize;
            while k < hashes && j + 1 + k < chars.len() && chars[j + 1 + k] == '#' {
                k += 1;
            }
            if k == hashes {
                return Some(j + 1 + hashes);
            }
        }
        j += 1;
    }
    Some(chars.len())
}

fn byte_string(chars: &[char], i: usize) -> Option<usize> {
    if !boundary(chars, i) || chars[i] != 'b' || i + 1 >= chars.len() {
        return None;
    }
    if chars[i + 1] == '"' {
        return Some(skip_escaped(chars, i + 1, '"', '\\'));
    }
    if chars[i + 1] == '\'' {
        return skip_char(chars, i + 1);
    }
    None
}

fn skip_escaped(chars: &[char], i: usize, quote: char, escape: char) -> usize {
    let mut j = i + 1;
    while j < chars.len() {
        if escape != '\0' && chars[j] == escape {
            j += 2;
            continue;
        }
        if chars[j] == quote {
            return j + 1;
        }
        j += 1;
    }
    chars.len()
}

fn skip_char(chars: &[char], i: usize) -> Option<usize> {
    if i >= chars.len() || chars[i] != '\'' {
        return None;
    }
    if i + 1 < chars.len() && chars[i + 1] == '\\' && i + 3 < chars.len() && chars[i + 3] == '\'' {
        return Some(i + 4);
    }
    if i + 2 < chars.len() && chars[i + 2] == '\'' {
        return Some(i + 3);
    }
    None
}

fn skip_ps(chars: &[char], i: usize) -> usize {
    let quote = chars[i];
    let mut j = i + 1;
    while j < chars.len() {
        if quote == '\'' && chars[j] == '\'' && j + 1 < chars.len() && chars[j + 1] == '\'' {
            j += 2;
            continue;
        }
        if quote == '"' && chars[j] == '`' {
            j += 2;
            continue;
        }
        if chars[j] == quote {
            return j + 1;
        }
        j += 1;
    }
    chars.len()
}

fn peek(chars: &[char], i: usize) -> Option<char> {
    chars.get(i + 1).copied()
}

fn bump(chars: &[char], from: usize, to: usize, line: &mut usize) {
    *line += chars[from..to].iter().filter(|c| **c == '\n').count();
}

fn hit(name: &str, line: usize, marker: &str) -> String {
    format!("{name}:{line}: {marker}")
}

fn two_slash() -> String {
    format!("{}{}", '/', '/')
}

fn slash_star() -> String {
    format!("{}{}", '/', '*')
}

fn hash_mark() -> String {
    char::from(35).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn comments_fail_then_pass() {
        let line = format!("fn demo() {{\n    {}{} hidden\n}}\n", '/', '/');
        let err = scan_text("demo.rs", &line).expect_err("line comment");
        eprintln!("fail {err}");
        assert!(err.contains(&two_slash()), "{err}");

        let open = format!("{}{}", '/', '*');
        let close = format!("{}{}", '*', '/');
        let block = format!("fn demo() {{\n    {open} hidden {close}\n}}\n");
        let err = scan_text("demo.rs", &block).expect_err("block comment");
        eprintln!("fail {err}");
        assert!(err.contains(&slash_star()), "{err}");

        let hashed = format!("{} hidden\nname = \"odgit\"\n", hash_mark());
        let err = scan_text("demo.toml", &hashed).expect_err("hash comment");
        eprintln!("fail {err}");
        assert!(err.contains(&hash_mark()), "{err}");

        scan_text("demo.rs", "fn demo() {\n    let value = 1;\n    value\n}\n")
            .expect("clean rust");
        eprintln!("pass clean rust");

        scan_text("demo.rs", "#[derive(Debug)]\npub struct Demo;\n").expect("attribute");
        eprintln!("pass attribute");

        scan_text(
            "demo.rs",
            "fn demo() {\n    let _path = r\"//nas/share\";\n}\n",
        )
        .expect("raw string");
        eprintln!("pass raw string");

        scan_product(Path::new(env!("CARGO_MANIFEST_DIR"))).expect("product");
        eprintln!("pass product");
    }
}
