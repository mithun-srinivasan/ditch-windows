use chrono::Local;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

use super::*;
use crate::engine::Outcome;
use crate::manifest::ModuleStatus;

struct Harness {
    app: App,
    jobs: Receiver<worker::Job>,
}

fn app() -> Harness {
    let (tx, jobs) = mpsc::channel();
    let mut app = App::new(Config::default(), true, tx);
    app.message(worker::Msg::Unlocked(vec![BackupInfo {
        id: "20261230T181500Z-a1b2c3".into(),
        time: Local::now(),
        hostname: "OLD-LAPTOP".into(),
    }]));
    Harness { app, jobs }
}

fn press(app: &mut App, code: KeyCode) {
    app.key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn render(app: &App, w: u16, h: u16) -> Buffer {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| view::draw(f, app)).unwrap();
    t.backend().buffer().clone()
}

fn screen_text(app: &App) -> String {
    let b = render(app, 90, 28);
    b.content().iter().map(|c| c.symbol()).collect()
}

fn preview(name: &str, details: &str, existing: u64) -> ModulePreview {
    ModulePreview {
        name: name.into(),
        details: details.into(),
        existing,
        ..Default::default()
    }
}

fn manifest() -> Box<Manifest> {
    let mut m: Manifest = serde_json::from_str(
        r#"{"schema_version":1,"backup_id":"20261230T181500Z-a1b2c3","hostname":"OLD-LAPTOP",
        "started_utc":"2026-12-30T18:15:00Z","completed_utc":"2026-12-30T18:16:00Z"}"#,
    )
    .unwrap();
    m.modules.insert(
        "wifi".into(),
        ModuleStatus {
            name: "wifi".into(),
            error: "netsh failed".into(),
            ..Default::default()
        },
    );
    m.into()
}

fn previewed() -> Harness {
    let mut h = app();
    let mut broken = preview("wifi", "", 0);
    broken.unavailable = Some("not saved: netsh failed".into());
    h.app.message(worker::Msg::Opened(
        manifest(),
        vec![
            preview(
                "files",
                "1284 files, 6.2 GiB in Documents, Desktop, Pictures",
                12,
            ),
            preview("fonts", "23 fonts", 0),
            preview("theme", "dark mode, accent #0078D4, wallpaper", 0),
            broken,
            preview("winget", "41 apps to install from Flathub", 0),
        ],
    ));
    h
}

#[test]
fn backing_up_sends_only_what_is_ticked() {
    let mut h = app();
    press(&mut h.app, KeyCode::Char('b'));
    press(&mut h.app, KeyCode::Char(' '));
    press(&mut h.app, KeyCode::Enter);
    let Ok(worker::Job::Backup(names)) = h.jobs.try_recv() else {
        panic!("expected a backup job");
    };
    assert_eq!(names, ["default-apps", "wifi", "fonts", "theme", "files"]);
    assert_eq!(h.app.screen, Screen::Busy);
}

#[test]
fn restore_needs_a_yes_and_skips_unavailable_items() {
    let mut h = previewed();
    press(&mut h.app, KeyCode::Enter);
    assert!(
        h.jobs.try_recv().is_err(),
        "nothing may start before the answer"
    );
    press(&mut h.app, KeyCode::Enter);
    assert!(h.app.popup.is_some(), "enter alone must not confirm");
    press(&mut h.app, KeyCode::Char('n'));
    assert!(h.jobs.try_recv().is_err());
    press(&mut h.app, KeyCode::Enter);
    press(&mut h.app, KeyCode::Char('y'));
    let Ok(worker::Job::Restore(names)) = h.jobs.try_recv() else {
        panic!("expected a restore job");
    };
    assert_eq!(names, ["files", "fonts", "theme", "winget"]);
}

#[test]
fn unavailable_items_cannot_be_ticked() {
    let mut h = previewed();
    h.app.cursor = 3;
    press(&mut h.app, KeyCode::Char(' '));
    press(&mut h.app, KeyCode::Char('a'));
    press(&mut h.app, KeyCode::Char('a'));
    assert!(!h.app.picks[3].on);
    assert_eq!(h.app.picked().len(), 4);
}

#[test]
fn nothing_selected_is_explained() {
    let mut h = previewed();
    press(&mut h.app, KeyCode::Char('a'));
    press(&mut h.app, KeyCode::Enter);
    assert!(h.app.popup.is_none());
    assert!(screen_text(&h.app).contains("Choose at least one"));
}

#[test]
fn new_passphrase_must_match() {
    let mut h = app();
    h.app.arriving = true;
    h.app.message(worker::Msg::NewRepository);
    assert_eq!(h.app.screen, Screen::Location, "nothing new on Linux");
    assert!(h.app.error.is_some());
    h.app.arriving = false;
    h.app.message(worker::Msg::NewRepository);
    for text in ["one", "two"] {
        text.chars()
            .for_each(|c| press(&mut h.app, KeyCode::Char(c)));
        press(&mut h.app, KeyCode::Enter);
    }
    assert!(h.jobs.try_recv().is_err());
    assert!(h.app.error.is_some());
    for _ in 0..2 {
        "quiet q?"
            .chars()
            .for_each(|c| press(&mut h.app, KeyCode::Char(c)));
        assert!(
            !screen_text(&h.app).contains("quiet"),
            "passphrase is visible"
        );
        press(&mut h.app, KeyCode::Enter);
    }
    assert!(
        matches!(h.jobs.try_recv(), Ok(worker::Job::Create { password, .. }) if password == "quiet q?")
    );
}

#[test]
fn every_screen_draws_at_any_size() {
    let mut h = previewed();
    h.app.work.steps = vec![("files".into(), None)];
    h.app.work.progress = Some(Progress {
        fraction: 1.5,
        files: 1,
        bytes: 2,
    });
    h.app.report = Report::default();
    let popups: [fn() -> Option<Popup>; 3] = [
        || None,
        || {
            Some(Popup::Confirm {
                text: "Restore?".into(),
                action: Confirmed::Restore,
            })
        },
        || {
            Some(Popup::Ask {
                path: PathBuf::from("C:/a/very/long/path/to/some/file.txt"),
                reply: mpsc::channel().0,
            })
        },
    ];
    for screen in [
        Screen::Location,
        Screen::Passphrase {
            first: None,
            new: true,
        },
        Screen::Home,
        Screen::PickBackup,
        Screen::Backups,
        Screen::Restore,
        Screen::Busy,
        Screen::Report,
        Screen::Settings,
        Screen::Help,
    ] {
        h.app.screen = screen;
        for popup in popups {
            h.app.popup = popup();
            for (w, x) in [(1, 1), (8, 3), (20, 5), (80, 24), (200, 60)] {
                render(&h.app, w, x);
            }
        }
    }
}

#[test]
fn a_damaged_backup_is_not_called_healthy() {
    let outcome = |state| Outcome {
        module: "wifi".into(),
        state,
        notes: Vec::new(),
    };
    let title = |states: &[State]| {
        let outcomes: Vec<_> = states.iter().map(|s| outcome(*s)).collect();
        worker::verify_title(&outcomes)
    };
    assert!(title(&[State::Done, State::Skipped]).contains("healthy"));
    assert!(title(&[State::Done, State::Failed]).contains("cannot be restored"));
}

#[test]
fn failures_are_shown() {
    let mut h = app();
    h.app.message(worker::Msg::Finished {
        title: "Restore finished",
        outcomes: vec![Outcome {
            module: "theme".into(),
            state: State::Failed,
            notes: vec!["write AccentPalette".into()],
        }],
        hint: String::new(),
    });
    assert!(!h.app.report.good);
    assert!(screen_text(&h.app).contains("write AccentPalette"));
}

/// Writes the real interface as HTML for the website:
/// `DITCH_SNAPSHOT=site/preview.html cargo test snapshot -- --ignored`
#[test]
#[ignore = "generates website assets"]
fn snapshot_for_website() {
    let path = std::env::var("DITCH_SNAPSHOT").expect("DITCH_SNAPSHOT");
    let time = "2026-12-30T18:15:00Z".parse::<chrono::DateTime<chrono::Utc>>();
    let mut h = previewed();
    h.app.demo = false;
    h.app.unlocked = true;
    h.app.config.repo_url = "/run/media/me/USB/ditch-windows-repo".into();
    h.app.previews[3] = preview("wifi", "6 networks", 0);
    h.app.picks[3].on = true;
    let restore = to_html(&render(&h.app, 82, 23));
    h.app.go(Screen::Home);
    h.app.cursor = 1;
    h.app.backups[0].time = time.unwrap().with_timezone(&Local);
    let home = to_html(&render(&h.app, 82, 23));
    let screen = |label: &str, html: &str| {
        format!("<pre class=\"screen\" tabindex=\"0\" aria-label=\"{label}\">{html}</pre>\n")
    };
    let html = screen("The main menu of ditch-windows", &home)
        + &screen("The restore preview in ditch-windows", &restore);
    std::fs::write(path, html).unwrap();
}

/// Every kind of colored text, for checking how it looks.
fn gallery() -> Vec<Buffer> {
    let draw = |app: &App| render(app, 90, 24);
    let mut h = app();
    let mut out = vec![draw(&h.app)];
    h.app.screen = Screen::Settings;
    out.push(draw(&h.app));

    h.app.screen = Screen::Passphrase {
        first: None,
        new: true,
    };
    h.app.input = "secret".into();
    h.app.error = Some("The two passphrases are different.".into());
    out.push(draw(&h.app));

    let steps = vec![
        ("theme".into(), Some(State::Done)),
        ("wifi".into(), Some(State::Failed)),
        ("fonts".into(), Some(State::Warning)),
        ("default-apps".into(), Some(State::Skipped)),
        ("files".into(), None),
        ("winget".into(), None),
    ];
    h.app.screen = Screen::Busy;
    h.app.work.title = "Backing up".into();
    h.app.work.current = Some("files".into());
    h.app.work.log = ["Saving Documents, Desktop, Pictures".to_string()].into();
    h.app.work.steps = steps.clone();
    // Around half, the edge of the bar runs through its label.
    for fraction in [0.05, 0.5, 1.0] {
        h.app.work.progress = Some(Progress {
            fraction,
            files: 642,
            bytes: 3_300_000_000,
        });
        out.push(draw(&h.app));
    }
    h.app.popup = Some(Popup::Ask {
        path: PathBuf::from("C:/Users/me/Documents/report.docx"),
        reply: mpsc::channel().0,
    });
    out.push(draw(&h.app));

    h.app.popup = None;
    h.app.screen = Screen::Report;
    for (title, good) in [("Backed up", true), ("Finished with problems", false)] {
        h.app.report = Report {
            title: title.into(),
            good,
            lines: steps
                .iter()
                .map(|(name, state)| (*state, name.clone(), "details".into()))
                .collect(),
            hint: "Press enter to go back.".into(),
        };
        out.push(draw(&h.app));
    }

    let mut h = previewed();
    out.push(draw(&h.app));
    press(&mut h.app, KeyCode::Enter);
    out.push(draw(&h.app));
    out
}

#[test]
fn text_is_readable_on_its_background() {
    fn luminance(c: Color) -> f64 {
        let Color::Rgb(r, g, b) = c else {
            panic!("{c:?} depends on the terminal")
        };
        let part = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b)
    }
    for screen in gallery() {
        for cell in screen.content() {
            let (a, b) = (luminance(cell.fg), luminance(cell.bg));
            let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            // The usual minimums: 3 for lines, 4.5 for text.
            let line = "╭╮╰╯│─".contains(cell.symbol());
            let least = if line { 3.0 } else { 4.5 };
            assert!(contrast >= least, "{cell:?} has contrast {contrast:.1}");
        }
    }
}

#[test]
fn every_language_fits_the_screen() {
    for (code, ..) in crate::lang::LANGUAGES {
        crate::lang::set(code);
        assert_eq!(gallery().len(), 11);
        let hints: String = render(&app().app, 80, 24)
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(hints.contains(" q "), "{code}: the key hints are cut off");
    }
}

fn to_html(b: &Buffer) -> String {
    let mut out = String::new();
    for y in 0..b.area.height {
        let mut last = String::new();
        for x in 0..b.area.width {
            let c = &b[(x, y)];
            let mut style = match c.fg {
                Color::Rgb(r, g, b) => format!("color:#{r:02x}{g:02x}{b:02x}"),
                _ => String::new(),
            };
            if let Color::Rgb(r, g, b) = c.bg
                && c.bg != view::PURPLE
            {
                style.push_str(&format!(";background:#{r:02x}{g:02x}{b:02x}"));
            }
            if c.modifier.contains(Modifier::BOLD) {
                style.push_str(";font-weight:700");
            }
            if style != last {
                if !last.is_empty() {
                    out.push_str("</span>");
                }
                if !style.is_empty() {
                    out.push_str(&format!("<span style=\"{style}\">"));
                }
                last = style;
            }
            out.push_str(&c.symbol().replace('&', "&amp;").replace('<', "&lt;"));
        }
        if !last.is_empty() {
            out.push_str("</span>");
        }
        out.push('\n');
    }
    out
}
