//! Keeps the documentation true: every file is explained, every link works, and
//! long functions say what their steps are for.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

/// The folder of the project.
fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Files below a folder that end in one of `endings`, with forward slashes.
fn files(folder: &str, endings: &[&str]) -> Vec<String> {
    WalkDir::new(root().join(folder))
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .map(|e| e.path().strip_prefix(root()).unwrap().to_path_buf())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .filter(|p| endings.iter().any(|end| p.ends_with(end)))
        .collect()
}

/// All guides, as path and text.
fn guides() -> Vec<(PathBuf, String)> {
    let mut names = files("docs", &[".md"]);
    names.extend(["README.md", "CONTRIBUTING.md", "SECURITY.md", "AGENTS.md"].map(String::from));
    names
        .into_iter()
        .map(|name| (name.clone().into(), read(&name)))
        .collect()
}

/// A file of the project, with plain line breaks.
fn read(name: &str) -> String {
    fs::read_to_string(root().join(name))
        .unwrap()
        .replace("\r\n", "\n")
}

/// Text without the blocks between ``` lines.
fn without_code(text: &str) -> String {
    text.split("```").step_by(2).collect()
}

/// The part of a link that leads to a heading, as GitHub makes it.
fn anchor(heading: &str) -> String {
    heading
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
        .collect::<String>()
        .trim()
        .replace(' ', "-")
}

#[test]
fn every_file_is_on_the_map() {
    let map = read("docs/FILES.md");
    let listed: BTreeSet<_> = map.split('`').skip(1).step_by(2).collect();
    let mut present = files("src", &[".rs", ".tsv"]);
    present.extend(files("tests", &[".rs"]));
    present.extend(files("scripts", &[""]));
    present.extend(files("packaging", &[""]));
    present.extend(files("site-src", &[".py", ".html"]));
    present.extend(files("media", &[".py"]));
    present.extend(files(
        "site",
        &[".html", ".css", ".js", ".sh", ".ps1", ".svg"],
    ));
    present.retain(|p| !p.contains("__pycache__"));
    assert!(present.len() > 50);
    for file in &present {
        assert!(listed.contains(file.as_str()), "not in FILES.md: {file}");
    }
    for name in listed.iter().filter(|n| n.contains('/')) {
        assert!(root().join(name).exists(), "in FILES.md, but gone: {name}");
    }
}

#[test]
fn every_link_in_the_guides_works() {
    for (path, text) in guides() {
        for link in without_code(&text).split("](").skip(1) {
            let link = link.split(')').next().unwrap();
            if link.starts_with("http") {
                continue;
            }
            let (file, heading) = link.split_once('#').unwrap_or((link, ""));
            let target = if file.is_empty() {
                root().join(&path)
            } else {
                root().join(&path).parent().unwrap().join(file)
            };
            let from = path.display();
            assert!(target.exists(), "{from}: {link} does not exist");
            if !heading.is_empty() {
                let text = without_code(&fs::read_to_string(target).unwrap());
                let found = text
                    .lines()
                    .filter(|l| l.starts_with('#'))
                    .any(|l| anchor(l.trim_start_matches('#').trim()) == heading);
                assert!(found, "{from}: {link} has no such heading");
            }
        }
    }
}

#[test]
fn every_command_of_the_protocol_has_steps() {
    let text = read("AGENTS.md");
    let protocol = text.split("## Protocol").nth(1).unwrap();
    let table = protocol.split("### ").next().unwrap();
    let commands: Vec<_> = table.lines().filter(|l| l.starts_with("| `")).collect();
    assert!(commands.len() >= 5);
    for row in commands {
        let steps = row.split("](#").nth(1).and_then(|l| l.split(')').next());
        let steps = steps.unwrap_or_else(|| panic!("no steps: {row}"));
        let section = protocol
            .split("\n### ")
            .find(|s| anchor(s.lines().next().unwrap()) == steps);
        let numbered = section.is_some_and(|s| s.contains("\n1. "));
        assert!(numbered, "no numbered steps: {steps}");
    }
}

#[test]
fn every_version_has_release_notes() {
    let notes = format!("docs/releases/v{}.md", env!("CARGO_PKG_VERSION"));
    assert!(root().join(&notes).is_file(), "write {notes}");
}

#[test]
fn long_functions_explain_their_steps() {
    const LONG: usize = 40;
    for name in files("src", &[".rs"]) {
        if name.ends_with("tests.rs") {
            continue;
        }
        let text = read(&name);
        let code = text.split("#[cfg(test)]").next().unwrap();
        let lines: Vec<_> = code.lines().collect();
        for (start, line) in lines.iter().enumerate() {
            let inner = line.trim_start();
            let declared = ["fn ", "pub fn ", "pub(crate) fn "];
            if !declared.iter().any(|d| inner.starts_with(d)) || line.ends_with(';') {
                continue;
            }
            // The function ends at the brace with the same indentation.
            let end = format!("{}}}", &line[..line.len() - inner.len()]);
            let body: Vec<_> = lines[start..].iter().take_while(|l| **l != end).collect();
            let explained = body.iter().any(|l| l.trim_start().starts_with("//"));
            assert!(
                body.len() <= LONG || explained,
                "{name}:{}: {} lines without a comment",
                start + 1,
                body.len()
            );
        }
    }
}
