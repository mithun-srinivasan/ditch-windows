//! Windows apps on Linux. A list of matching apps says what to install from
//! [Flathub](https://flathub.org); everything else goes on a checklist.

use std::fmt::Write as _;
use std::process::Command;

use anyhow::Result;

use super::Restored;
use crate::engine::{Engine, ModulePreview};
use crate::restore_files::write_checklist;
use crate::util::count;
use crate::{paths, proc};

/// The matching apps, one per line. See the comment at the top of the file.
const CATALOG: &str = include_str!("linux_apps.tsv");

/// An app in the catalog.
#[derive(Debug, PartialEq)]
struct Entry {
    /// Its id in winget.
    winget: &'static str,
    /// Its id on Flathub.
    flathub: &'static str,
    /// Name of the app when it is a replacement and not the same one.
    replacement: Option<&'static str>,
}

/// Reads the catalog.
fn catalog() -> impl Iterator<Item = Entry> {
    CATALOG
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|line| {
            let mut parts = line.trim_end().split('\t');
            Some(Entry {
                winget: parts.next()?,
                flathub: parts.next()?,
                replacement: parts.next(),
            })
        })
}

/// Finds the match for a winget id. Variants such as `Mozilla.Firefox.de`
/// belong to `Mozilla.Firefox`.
fn find(id: &str) -> Option<Entry> {
    let id = id.to_lowercase();
    catalog()
        .filter(|e| {
            let known = e.winget.to_lowercase();
            id.strip_prefix(&known)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        })
        .max_by_key(|e| e.winget.len())
}

/// What to do with a list of Windows apps.
#[derive(Debug, Default)]
struct Plan {
    /// Flathub ids to install.
    install: Vec<&'static str>,
    /// Apps to look at yourself, with a replacement if one is known.
    by_hand: Vec<(String, Option<Entry>)>,
}

/// Sorts apps into those that can be installed and the rest.
fn plan(ids: &[String]) -> Plan {
    let mut plan = Plan::default();
    for id in ids {
        match find(id) {
            Some(e) if e.replacement.is_none() => plan.install.push(e.flathub),
            other => plan.by_hand.push((id.clone(), other)),
        }
    }
    plan.install.sort_unstable();
    plan.install.dedup();
    plan
}

/// Says what a restore would do. `manual` counts the apps winget did not know.
pub fn preview(ids: &[String], manual: usize) -> ModulePreview {
    let plan = plan(ids);
    let by_hand = plan.by_hand.len() + manual;
    let mut notes = Vec::new();
    if by_hand > 0 {
        notes.push(format!(
            "{} without a match; you get a checklist with suggestions",
            count(by_hand, "app")
        ));
    }
    ModulePreview {
        details: format!(
            "{} to install from Flathub",
            count(plan.install.len(), "app")
        ),
        notes,
        ..Default::default()
    }
}

/// Writes the checklist, then installs what Flathub has.
pub fn restore(e: &Engine, ids: &[String], manual: &[String]) -> Result<Restored> {
    let plan = plan(ids);
    let list = paths::restored_dir().join("apps-on-linux.md");
    write_checklist(&list, checklist(&plan, manual).as_bytes())?;
    let mut result = Restored::default();
    result
        .notes
        .push(format!("Checklist of apps: {}", list.display()));
    if plan.install.is_empty() {
        return Ok(result);
    }
    let Some(flatpak) = proc::which("flatpak") else {
        result.warnings.push(
            "Flatpak is not installed. Set it up as shown on https://flathub.org/setup, then restore the apps again"
                .into(),
        );
        return Ok(result);
    };
    let run = |args: &[&str]| proc::run(Command::new(&flatpak).args(args), |_| true);
    // Add Flathub for this user only, which needs no administrator.
    let source = "https://dl.flathub.org/repo/flathub.flatpakrepo";
    let out = run(&["remote-add", "--user", "--if-not-exists", "flathub", source])?;
    if !out.ok() {
        result
            .warnings
            .push(format!("Flathub could not be added: {}", out.message()));
        return Ok(result);
    }
    let mut installed = 0;
    // One at a time, so that a problem with one spares the others.
    for app in &plan.install {
        e.say(format!("Installing {app}"));
        let options = ["install", "--user", "--noninteractive", "--or-update"];
        let out = run(&[&options[..], &["flathub", app]].concat())?;
        if out.ok() {
            installed += 1;
        } else {
            result.warnings.push(format!("{app}: {}", out.message()));
        }
    }
    result
        .notes
        .insert(0, format!("{} installed", count(installed, "app")));
    Ok(result)
}

/// The Markdown list to work through.
fn checklist(plan: &Plan, manual: &[String]) -> String {
    let mut out = String::from("# Your Windows apps on Linux\n");
    if !plan.install.is_empty() {
        out.push_str("\n## On Flathub\n\n");
        out.push_str("These are installed for you. If one is missing, run its command.\n\n");
        for app in &plan.install {
            let _ = writeln!(out, "- `flatpak install flathub {app}`");
        }
    }
    if !plan.by_hand.is_empty() || !manual.is_empty() {
        out.push_str("\n## To look at yourself\n\n");
        out.push_str(
            "Try your app store first. For Windows-only programs, there is Wine or Bottles.\n\n",
        );
        for (id, entry) in &plan.by_hand {
            let _ = write!(out, "- [ ] {id}");
            if let Some(e) = entry
                && let Some(name) = e.replacement
            {
                let _ = write!(
                    out,
                    ": try {name} (`flatpak install flathub {}`)",
                    e.flathub
                );
            }
            out.push('\n');
        }
        for name in manual {
            let _ = writeln!(out, "- [ ] {}", name.replace(['\r', '\n'], " "));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_is_well_formed() {
        let mut seen = std::collections::BTreeSet::new();
        for e in catalog() {
            assert!(e.winget.contains('.'), "{e:?}");
            assert!(e.flathub.matches('.').count() >= 2, "{e:?}");
            assert!(e.replacement != Some(""), "{e:?}");
            assert!(seen.insert(e.winget.to_lowercase()), "twice: {e:?}");
        }
        assert!(seen.len() > 40);
    }

    #[test]
    fn installs_only_the_same_app() {
        let ids = ["Mozilla.Firefox.de", "Microsoft.Office", "Some.Tool"].map(String::from);
        let plan = plan(&ids);
        assert_eq!(plan.install, ["org.mozilla.firefox"]);
        let text = checklist(&plan, &["Old Game".into()]);
        assert!(text.contains("Microsoft.Office: try LibreOffice"), "{text}");
        assert!(text.contains("- [ ] Some.Tool\n"), "{text}");
        assert!(text.contains("- [ ] Old Game"), "{text}");
        assert!(find("Mozilla.FirefoxOther").is_none());
    }
}
