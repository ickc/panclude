//! Paths: as written, and with their links resolved (SPEC.md, section 2).

use std::io;
use std::path::{Component, Path, PathBuf};

/// A path with `.` and `..` resolved by its text alone (`..` at the top
/// stays there).
pub fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => _ = out.pop(),
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => out.push(".."),
            },
            part => out.push(part),
        }
    }
    out
}

/// An absolute path with its symbolic links resolved, part by part. A part
/// that is no link, or is not there, is kept as it is, so a path of nothing
/// has an answer too. More than 40 links is an error.
pub fn resolve(path: &Path) -> io::Result<PathBuf> {
    let mut left = 40;
    let mut out = PathBuf::new();
    let mut todo: Vec<PathBuf> = parts(path);
    while let Some(part) = todo.pop() {
        match part.components().next() {
            Some(Component::CurDir) | None => continue,
            Some(Component::ParentDir) => {
                out.pop();
                continue;
            }
            // (on Windows the prefix alone is no root, and pushing a root
            // after it keeps it)
            Some(Component::Prefix(_) | Component::RootDir) => {
                out.push(part);
                continue;
            }
            Some(Component::Normal(_)) => {}
        }
        let next = out.join(&part);
        match std::fs::read_link(&next) {
            Ok(target) => {
                if left == 0 {
                    return Err(io::Error::other("too many symbolic links"));
                }
                left -= 1;
                todo.extend(parts(&target));
                if target.is_absolute() {
                    out.clear();
                }
            }
            Err(_) => out = next,
        }
    }
    Ok(out)
}

/// A path's parts, the last one first.
fn parts(path: &Path) -> Vec<PathBuf> {
    let parts = path.components().rev();
    parts.map(|p| PathBuf::from(p.as_os_str())).collect()
}

/// A URL: a scheme of two letters or more, then a colon. One letter and a
/// colon is a Windows drive.
pub fn is_url(path: &str) -> bool {
    scheme(path).is_some_and(|scheme| scheme.len() >= 2)
}

fn scheme(text: &str) -> Option<&str> {
    let (scheme, _) = text.split_once(':')?;
    let mut chars = scheme.chars();
    let first = chars.next()?.is_ascii_alphabetic();
    let rest = chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
    (first && rest).then_some(scheme)
}

/// The directory part of a path, as written, with `/` between its parts;
/// empty when it has none.
fn directory_of(path: &str) -> String {
    let path = slashes(path);
    let Some((mut dir, _)) = path.rsplit_once('/') else {
        return String::new();
    };
    if dir.is_empty() {
        return "/".into();
    }
    while let Some(rest) = dir.strip_prefix("./") {
        dir = rest;
    }
    if dir == "." {
        String::new()
    } else {
        dir.into()
    }
}

/// A path as it is shown, with `/` on every system.
pub fn slashes(path: &str) -> String {
    match cfg!(windows) {
        true => path.replace('\\', "/"),
        false => path.into(),
    }
}

/// An image's or a link's target, or an `include`, written in a file whose
/// relative paths have `prefix` in front.
pub fn rebase(target: &str, prefix: &str) -> String {
    let relative = !target.is_empty()
        && !target.starts_with(['#', '?', '/', '\\'])
        && scheme(target).is_none();
    if !relative || prefix.is_empty() {
        return target.into();
    }
    let separator = if prefix.ends_with('/') { "" } else { "/" };
    let target = target.strip_prefix("./").unwrap_or(target);
    format!("{prefix}{separator}{target}")
}

/// What goes in front of the relative paths of a file included as `include`
/// by a file with the prefix `outer`.
pub fn inner_prefix(outer: &str, include: &str) -> String {
    match directory_of(include) {
        dir if dir.is_empty() => outer.into(),
        dir => rebase(&dir, outer),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_written() {
        let lex = |p: &str| lexical(Path::new(p));
        assert_eq!(lex("a/./b/../c"), Path::new("a/c"));
        assert_eq!(lex("../a/../../b"), Path::new("../../b"));
        assert_eq!(lex("/../a"), Path::new("/a"));
    }

    #[test]
    fn urls() {
        assert!(is_url("https://a") && is_url("file:x"));
        assert!(!is_url("C:/a") && !is_url("a/b:c") && !is_url("1a:b") && !is_url("a"));
    }

    #[test]
    fn prefixes() {
        assert_eq!(rebase("./i.png", "a/b"), "a/b/i.png");
        assert_eq!(rebase("#x", "a"), "#x");
        assert_eq!(rebase("C:/x", "a"), "C:/x");
        assert_eq!(rebase("../i.png", "a"), "a/../i.png");
        assert_eq!(inner_prefix("", "./a/b.md"), "a");
        assert_eq!(inner_prefix("x", "a/b.md"), "x/a");
        assert_eq!(inner_prefix("x", "b.md"), "x");
        assert_eq!(inner_prefix("x", "/b.md"), "/");
    }
}
