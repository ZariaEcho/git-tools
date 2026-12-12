use sha2::{Digest, Sha256};

pub fn user_branch(username: &str) -> String {
    format!("users/{}", slug(username))
}

pub fn slug(username: &str) -> String {
    let lower = username.to_lowercase();
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in lower.chars() {
        let keep = ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' || ch == '-';
        if keep {
            out.push(ch);
            prev_dash = ch == '-';
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.chars().count() < 2 {
        let digest = Sha256::digest(username.as_bytes());
        let hex: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
        return format!("user-{hex}");
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_username() {
        assert_eq!(slug("ZhangSan"), "zhangsan");
        assert_eq!(user_branch("ZhangSan"), "users/zhangsan");
        assert_eq!(slug("A_B"), "a_b");
        assert_eq!(slug("x.y"), "x.y");
        assert_eq!(slug("a  b"), "a-b");
        assert_eq!(slug("--ab--"), "ab");
    }

    #[test]
    fn chinese_username_uses_hash() {
        let s = slug("张三");
        assert!(s.starts_with("user-"), "{s}");
        assert_eq!(s.len(), "user-".len() + 8);
        assert!(s
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'-' || b.is_ascii_lowercase()));
        assert_eq!(s, slug("张三"));
        let digest = Sha256::digest("张三".as_bytes());
        let hex: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
        assert_eq!(s, format!("user-{hex}"));
    }

    #[test]
    fn too_short_uses_hash() {
        assert_eq!(slug("ab"), "ab");
        let a = slug("a");
        let b = slug("b");
        assert!(a.starts_with("user-"));
        assert!(b.starts_with("user-"));
        assert_ne!(a, b);
        assert!(slug("李").starts_with("user-"));
        assert!(slug("***").starts_with("user-"));
        assert_ne!(slug("A"), slug("a"));
    }
}
