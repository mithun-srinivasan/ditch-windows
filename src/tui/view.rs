//! Drawing only. Nothing here changes state.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Clear, Gauge, Padding, Paragraph, Wrap};

use super::{App, HOME_MENU, Popup, Screen};
use crate::engine::State;
use crate::lang::{self, t, tf};
use crate::modules::describe;
use crate::paths;
use crate::storage;
use crate::util::{human_bytes, truncate};

// From rust-lang.org.
/// Title bar, cursor and progress.
const YELLOW: Color = Color::Rgb(255, 200, 50);
/// Background.
pub(super) const PURPLE: Color = Color::Rgb(46, 36, 89);
// From rustfoundation.org.
/// Border of questions that change something.
const RUST: Color = Color::Rgb(211, 69, 22);
/// Background of pop-ups, key caps and the empty part of the progress bar.
const NAVY: Color = Color::Rgb(30, 38, 80);
/// Things that can be switched or typed.
const SKY: Color = Color::Rgb(149, 189, 220);
// Rust's green and orange, lightened until they are readable on purple.
/// Success.
const GOOD: Color = Color::Rgb(111, 211, 191);
/// Failure.
const BAD: Color = Color::Rgb(255, 154, 117);
/// Needs attention.
const WARN: Color = YELLOW;
/// Secondary text.
const QUIET: Color = Color::Rgb(185, 180, 214);
/// Frames around content.
const LINE: Color = Color::Rgb(143, 132, 201);
/// Background of the selected row.
const CHOSEN: Color = Color::Rgb(67, 54, 122);
/// Normal text.
const TEXT: Color = Color::Rgb(255, 255, 255);

/// Widest the content gets, because long lines are hard to read.
const WIDTH: u16 = 92;

/// Draws the whole screen: title bar, current screen, key hints, and a pop-up
/// on top if there is one.
pub fn draw(frame: &mut Frame, app: &App) {
    let full = frame.area();
    // Our own background, so the colors work in light and dark terminals.
    frame.render_widget(Block::new().style(Style::new().fg(TEXT).bg(PURPLE)), full);
    let band = Rect {
        height: full.height.min(1),
        ..full
    };
    frame.render_widget(Block::new().style(Style::new().fg(PURPLE).bg(YELLOW)), band);
    // Center the content in a wide terminal.
    let width = full.width.min(WIDTH);
    let area = Rect {
        x: full.x + (full.width - width) / 2,
        width,
        ..full
    };
    let [head, _, body, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(2),
    ])
    .areas(area.inner(ratatui::layout::Margin::new(2, 0)));

    header(frame, head, app);
    match &app.screen {
        Screen::Location => location(frame, body, app),
        Screen::Passphrase { first, new } => passphrase(frame, body, app, first.is_some(), *new),
        Screen::Home => home(frame, body, app),
        Screen::PickBackup => pick_backup(frame, body, app),
        Screen::Backups => backups(frame, body, app),
        Screen::Restore => restore(frame, body, app),
        Screen::Busy => busy(frame, body, app),
        Screen::Report => report(frame, body, app),
        Screen::Settings => settings(frame, body, app),
        Screen::Help => help(frame, body, app),
    }
    frame.render_widget(
        Paragraph::new(key_hints(app)).wrap(Wrap { trim: true }),
        foot,
    );
    if let Some(popup) = &app.popup {
        draw_popup(frame, area, popup);
    }
}

/// The title, where the backups are, and the version.
fn header(frame: &mut Frame, area: Rect, app: &App) {
    let mut title = vec![Span::styled(
        "ditch-windows",
        Style::new().add_modifier(Modifier::BOLD),
    )];
    if app.demo {
        title.push(Span::raw(format!("  {}", t("demo, all data is made up"))));
    } else if app.unlocked {
        let place = truncate(&storage::redact(&app.config.repo_url), 60);
        title.push(Span::raw(format!("  {place}")));
    }
    let version = concat!("v", env!("CARGO_PKG_VERSION"));
    let [left, right] =
        Layout::horizontal([Constraint::Min(1), Constraint::Length(version.len() as u16)])
            .areas(area);
    frame.render_widget(Paragraph::new(Line::from(title)), left);
    frame.render_widget(Paragraph::new(version), right);
}

/// The keys that work on the current screen, and what they do.
fn keys(app: &App) -> Vec<(&'static str, &'static str)> {
    let moves = ("↑↓", t("move"));
    let quit = ("q", t("quit"));
    let back = ("esc", t("back"));
    match app.screen {
        Screen::Location | Screen::Passphrase { .. } => vec![
            ("enter", t("continue")),
            ("ctrl+u", t("clear")),
            back,
            ("ctrl+c", t("quit")),
        ],
        Screen::Home => vec![moves, ("enter", t("choose")), quit],
        Screen::PickBackup | Screen::Restore => vec![
            moves,
            ("space", t("on/off")),
            ("a", t("all")),
            if app.screen == Screen::Restore {
                ("enter", t("restore"))
            } else {
                ("enter", t("back up"))
            },
            back,
        ],
        Screen::Backups if app.backups.is_empty() => vec![back, quit],
        Screen::Backups => vec![moves, ("enter", t("preview")), back, quit],
        Screen::Busy => vec![("esc", t("stop"))],
        Screen::Report | Screen::Help => {
            vec![("↑↓", t("scroll")), ("enter", t("done")), quit]
        }
        Screen::Settings => vec![moves, ("enter", t("change")), back, quit],
    }
}

/// The key hints at the bottom, each key drawn like a key cap.
fn key_hints(app: &App) -> Line<'static> {
    let mut spans = Vec::new();
    for (key, label) in keys(app) {
        spans.push(cap(key));
        spans.push(Span::styled(format!(" {label}   "), Style::new().fg(QUIET)));
    }
    Line::from(spans)
}

/// A key cap.
fn cap(key: &str) -> Span<'static> {
    Span::styled(
        format!(" {key} "),
        Style::new()
            .fg(YELLOW)
            .bg(NAVY)
            .add_modifier(Modifier::BOLD),
    )
}

/// Draws a frame with a title and returns the space inside.
fn panel(frame: &mut Frame, area: Rect, title: &str, color: Color) -> Rect {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(LINE))
        .title(Span::styled(
            format!(" {title} "),
            Style::new().fg(color).add_modifier(Modifier::BOLD),
        ))
        .padding(Padding::new(1, 1, 1, 0));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// A bold line.
fn heading(text: &str) -> Line<'static> {
    Line::styled(text.to_string(), Style::new().add_modifier(Modifier::BOLD))
}

/// A line of secondary text.
fn quiet(text: impl Into<String>) -> Line<'static> {
    Line::styled(text.into(), Style::new().fg(QUIET))
}

/// Lines of text, wrapped to fit.
fn text(frame: &mut Frame, area: Rect, lines: Vec<Line<'static>>) {
    frame.render_widget(
        Paragraph::new(Text::from(lines)).wrap(Wrap { trim: false }),
        area,
    );
}

/// The current error, or an empty line so that nothing jumps.
fn error_line(app: &App) -> Line<'static> {
    match &app.error {
        Some(e) => Line::styled(e.clone(), Style::new().fg(BAD)),
        None => Line::default(),
    }
}

/// A text field with the cursor at its end.
fn field(frame: &mut Frame, area: Rect, value: &str) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(YELLOW))
        .padding(Padding::horizontal(1));
    let inner = block.inner(area);
    // Keep the end of long input visible.
    let room = inner.width.saturating_sub(1) as usize;
    let skip = value.chars().count().saturating_sub(room);
    let shown: String = value.chars().skip(skip).collect();
    let cursor = inner.x + Line::raw(shown.as_str()).width() as u16;
    frame.render_widget(Paragraph::new(shown).block(block), area);
    frame.set_cursor_position((cursor.min(inner.right().saturating_sub(1)), inner.y));
}

/// A titled panel with an introduction, a text field, and room for an error.
fn form(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    title: &str,
    intro: Vec<Line<'static>>,
    value: &str,
) {
    let area = panel(frame, area, title, TEXT);
    let wide = usize::from(area.width.max(1));
    let rows: usize = intro.iter().map(|l| l.width() / wide + 1).sum();
    let [top, input, bottom] = Layout::vertical([
        Constraint::Length(rows as u16 + 1),
        Constraint::Length(3),
        Constraint::Min(1),
    ])
    .areas(area);
    text(frame, top, intro);
    field(frame, input, value);
    text(frame, bottom, vec![error_line(app)]);
}

/// Asks where backups should go, or where they are.
fn location(frame: &mut Frame, area: Rect, app: &App) {
    let example = |place: &str, about: &str| quiet(format!("  {place:<33}{about}"));
    let intro = if cfg!(windows) {
        vec![
            Line::raw(t(
                "Use another drive if you plan to leave or reinstall Windows. A few examples:",
            )),
            Line::default(),
            example("E:", t("a folder on a USB drive")),
            example(r"D:\Backups\my-pc", t("any folder")),
            example("s3:s3.amazonaws.com/bucket/pc", t("S3 storage")),
            example("rclone:gdrive:pc", t("anything rclone supports")),
        ]
    } else {
        vec![
            Line::raw(t(
                "Where is the backup you made on Windows? A few examples:",
            )),
            Line::default(),
            example(
                "/media/me/USB/ditch-windows-repo",
                t("a folder on a USB drive"),
            ),
            example("s3:s3.amazonaws.com/bucket/pc", t("S3 storage")),
            example("rclone:gdrive:pc", t("anything rclone supports")),
        ]
    };
    let title = t("Where should your backups go?");
    form(frame, area, app, title, intro, &app.input);
}

/// Asks for a passphrase: an existing one, a new one, or the new one again.
fn passphrase(frame: &mut Frame, area: Rect, app: &App, again: bool, new: bool) {
    let place = truncate(&storage::redact(&app.config.repo_url), 60);
    let (title, intro) = match (new, again) {
        (false, _) => (
            t("Enter your backup passphrase"),
            vec![
                quiet(tf("Location: {}", &[&place])),
                quiet(t("First time here? Type the passphrase you want to use.")),
            ],
        ),
        (true, false) => (
            t("Create a passphrase"),
            vec![
                Line::raw(t(
                    "There is no backup at this location yet. The passphrase encrypts everything.",
                )),
                Line::styled(
                    t("If you lose it, nobody can open the backup. Keep a copy away from this PC."),
                    Style::new().fg(WARN),
                ),
            ],
        ),
        (true, true) => (
            t("Type it once more"),
            vec![Line::raw(t("This makes sure there is no typo."))],
        ),
    };
    let dots = "•".repeat(app.input.chars().count());
    form(frame, area, app, title, intro, &dots);
}

/// A row of a list. The selected one is highlighted across the whole width.
fn row(selected: bool, width: u16, spans: Vec<Span<'static>>) -> Line<'static> {
    let mut all = vec![Span::styled(
        if selected { "▌ " } else { "  " },
        Style::new().fg(YELLOW),
    )];
    all.extend(spans);
    let mut line = Line::from(all);
    if selected {
        let missing = usize::from(width).saturating_sub(line.width());
        line.push_span(Span::raw(" ".repeat(missing)));
        for span in &mut line.spans {
            if span.style.bg.is_none() {
                span.style = span.style.bg(CHOSEN);
            }
            span.style = span.style.add_modifier(Modifier::BOLD);
        }
    }
    line
}

/// The main menu, next to a summary of the backups when there is room.
fn home(frame: &mut Frame, area: Rect, app: &App) {
    let wide = area.width >= 72;
    // Side by side, or below each other in a narrow window.
    let [left, right] = if wide {
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
            .spacing(1)
            .areas(area)
    } else {
        Layout::vertical([Constraint::Length(11), Constraint::Min(0)]).areas(area)
    };
    let menu = panel(frame, left, t("What do you want to do?"), TEXT);
    let mut lines = Vec::new();
    for (i, (key, (name, _))) in ["b", "r", "v", "s", "?", "q"]
        .into_iter()
        .zip(HOME_MENU)
        .enumerate()
    {
        lines.push(row(
            i == app.cursor,
            menu.width,
            vec![cap(key), Span::raw(format!("  {}", t(name)))],
        ));
    }
    lines.push(Line::default());
    // Explain the selected row below the list.
    let about = HOME_MENU.get(app.cursor).map_or("", |(_, about)| about);
    if !about.is_empty() {
        lines.push(quiet(t(about)));
    }
    text(frame, menu, lines);

    // What is known about the backups.
    let status = panel(frame, right, t("Your backups"), TEXT);
    let mut lines = match app.backups.first() {
        Some(b) => vec![
            Line::styled(t("Last backup"), Style::new().fg(QUIET)),
            Line::styled(
                b.time.format("%Y-%m-%d %H:%M").to_string(),
                Style::new().fg(YELLOW).add_modifier(Modifier::BOLD),
            ),
            Line::raw(truncate(&b.hostname, 40)),
            Line::default(),
            quiet(tf("Backups: {}", &[&app.backups.len()])),
        ],
        None => vec![
            Line::styled(t("No backups yet."), Style::new().fg(WARN)),
            quiet(if cfg!(windows) {
                t("Start with Back up.")
            } else {
                t("Make one on Windows first, then come back here.")
            }),
        ],
    };
    if !cfg!(windows) && !app.backups.is_empty() {
        lines.push(Line::default());
        lines.push(Line::raw(t(
            "Welcome to Linux. Choose Restore to bring your things over.",
        )));
    }
    text(frame, status, lines);
}

/// A box that is ticked or not.
fn checkbox(on: bool) -> Span<'static> {
    if on {
        Span::styled("[x] ", Style::new().fg(SKY))
    } else {
        Span::styled("[ ] ", Style::new().fg(QUIET))
    }
}

/// Renders lines, scrolled so that line `focus` stays visible.
fn scrolled(frame: &mut Frame, area: Rect, lines: Vec<Line<'static>>, focus: usize) {
    let offset = (focus + 3).saturating_sub(area.height as usize) as u16;
    frame.render_widget(Paragraph::new(Text::from(lines)).scroll((offset, 0)), area);
}

/// Chooses what to back up.
fn pick_backup(frame: &mut Frame, area: Rect, app: &App) {
    let area = panel(frame, area, t("What should be saved?"), TEXT);
    let mut lines = Vec::new();
    for (i, p) in app.picks.iter().enumerate() {
        let (title, about) = describe(&p.name);
        let about = if p.name == "files" && !app.demo {
            app.config
                .profile(None)
                .map(|(_, p)| p.include_globs.join(", "))
                .unwrap_or_default()
        } else {
            t(about).to_string()
        };
        lines.push(row(
            i == app.cursor,
            area.width,
            vec![
                checkbox(p.on),
                Span::raw(format!("{:<17}", t(title))),
                Span::styled(about, Style::new().fg(QUIET)),
            ],
        ));
    }
    lines.push(Line::default());
    lines.push(error_line(app));
    scrolled(frame, area, lines, app.cursor);
}

/// Chooses which backup to look at.
fn backups(frame: &mut Frame, area: Rect, app: &App) {
    let area = panel(frame, area, t("Choose a backup to preview"), TEXT);
    let mut lines = Vec::new();
    if app.backups.is_empty() {
        lines.push(Line::raw(t("There are no backups here yet.")));
    }
    for (i, b) in app.backups.iter().enumerate() {
        lines.push(row(
            i == app.cursor,
            area.width,
            vec![
                Span::raw(b.time.format("%Y-%m-%d %H:%M   ").to_string()),
                Span::raw(format!("{:<18}", truncate(&b.hostname, 17))),
                Span::styled(b.id.clone(), Style::new().fg(QUIET)),
            ],
        ));
    }
    scrolled(frame, area, lines, app.cursor);
}

/// The preview, and the choice of what to restore.
fn restore(frame: &mut Frame, area: Rect, app: &App) {
    let title = app.manifest.as_ref().map_or_else(String::new, |m| {
        let time = m.started_utc.with_timezone(&chrono::Local);
        tf(
            "Preview: {} from {}",
            &[&m.hostname, &time.format("%Y-%m-%d %H:%M")],
        )
    });
    let area = panel(frame, area, &title, TEXT);
    let mut lines = vec![quiet(t("Nothing has been changed yet.")), Line::default()];
    let mut focus = 0;
    for (i, p) in app.previews.iter().enumerate() {
        if i == app.cursor {
            focus = lines.len();
        }
        let title = Span::raw(format!("{:<17}", t(describe(&p.name).0)));
        let on = app.picks.get(i).is_some_and(|p| p.on);
        let spans = match &p.unavailable {
            Some(why) => vec![
                Span::styled(" -  ", Style::new().fg(QUIET)),
                title,
                Span::styled(why.clone(), Style::new().fg(WARN)),
            ],
            None => vec![checkbox(on), title, Span::raw(p.details.clone())],
        };
        lines.push(row(i == app.cursor, area.width, spans));
        let indent = " ".repeat(23);
        if p.existing > 0 {
            let existing = tf("Already on this PC: {}", &[&p.existing]);
            lines.push(quiet(format!("{indent}{existing}")));
        }
        for note in &p.notes {
            lines.push(quiet(format!("{indent}{note}")));
        }
    }
    lines.push(Line::default());
    lines.push(quiet(format!("{}.", t(app.config.conflict_mode.explain()))));
    lines.push(error_line(app));
    scrolled(frame, area, lines, focus);
}

/// The symbol in front of a module: how it went, or that it is running.
fn mark(state: Option<State>, current: bool) -> Span<'static> {
    let (symbol, color) = match state {
        Some(State::Done) => ("✓ ", GOOD),
        Some(State::Warning) => ("! ", WARN),
        Some(State::Skipped) => ("- ", QUIET),
        Some(State::Failed) => ("✗ ", BAD),
        None if current => ("▸ ", YELLOW),
        None => ("· ", QUIET),
    };
    Span::styled(symbol, Style::new().fg(color))
}

/// Work in progress: the steps, a progress bar and the latest messages.
fn busy(frame: &mut Frame, area: Rect, app: &App) {
    let work = &app.work;
    let title = if work.stopping {
        t("Stopping and cleaning up")
    } else {
        &work.title
    };
    let area = panel(frame, area, title, TEXT);
    let steps = work.steps.len() as u16;
    // The steps, then the progress bar, and the rest for messages.
    let [top, bar, log] = Layout::vertical([
        Constraint::Length(if steps == 0 { 0 } else { steps + 1 }),
        Constraint::Length(2),
        Constraint::Min(1),
    ])
    .areas(area);
    let lines = work
        .steps
        .iter()
        .map(|(name, state)| {
            let current = work.current.as_deref() == Some(name);
            let style = if current {
                Style::new().add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };
            Line::from(vec![
                mark(*state, current),
                Span::styled(t(describe(name).0), style),
            ])
        })
        .collect();
    text(frame, top, lines);
    if let Some(p) = &work.progress {
        let [gauge, _] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(bar);
        let fraction = p.fraction.clamp(0.0, 1.0);
        frame.render_widget(
            Gauge::default()
                .gauge_style(Style::new().fg(YELLOW).bg(NAVY))
                .ratio(fraction)
                .label(tf(
                    "{}%  {} files, {}",
                    &[
                        &format!("{:.0}", fraction * 100.0),
                        &p.files,
                        &human_bytes(p.bytes),
                    ],
                )),
            gauge,
        );
    }
    // Show the latest messages that fit.
    let room = log.height as usize;
    let lines = work
        .log
        .iter()
        .skip(work.log.len().saturating_sub(room))
        .map(|l| quiet(truncate(l, log.width as usize)))
        .collect();
    text(frame, log, lines);
}

/// The result of a job, one line for each module.
fn report(frame: &mut Frame, area: Rect, app: &App) {
    let r = &app.report;
    let area = panel(frame, area, &r.title, if r.good { GOOD } else { WARN });
    let mut lines = Vec::new();
    for (state, name, detail) in &r.lines {
        let mut spans = vec![mark(*state, false)];
        if !name.is_empty() {
            spans.push(Span::styled(
                format!("{:<17}", t(describe(name).0)),
                Style::new().add_modifier(Modifier::BOLD),
            ));
        }
        spans.push(Span::raw(detail.clone()));
        lines.push(Line::from(spans));
    }
    lines.push(Line::default());
    lines.push(quiet(r.hint.clone()));
    let paragraph = Paragraph::new(Text::from(lines)).wrap(Wrap { trim: false });
    frame.render_widget(paragraph.scroll((app.cursor.min(500) as u16, 0)), area);
}

/// The settings and their current values.
fn settings(frame: &mut Frame, area: Rect, app: &App) {
    let area = panel(frame, area, t("Settings"), TEXT);
    let yes = |b: bool| if b { t("yes") } else { t("no") }.to_string();
    // The order matters: `settings_key` changes a setting by its row.
    let rows = [
        (
            t("Backup location"),
            if app.demo {
                t("a temporary demo folder").into()
            } else {
                truncate(&storage::redact(&app.config.repo_url), 44)
            },
        ),
        (
            t("Existing files"),
            t(app.config.conflict_mode.label()).to_string(),
        ),
        (
            t("Verify after backup"),
            yes(app.config.verify_after_backup),
        ),
        (
            t("Reinstall exact app versions"),
            yes(app.config.pin_app_versions),
        ),
        (t("Language"), lang::name(&app.config.language).to_string()),
    ];
    let mut lines = Vec::new();
    for (i, (name, value)) in rows.into_iter().enumerate() {
        lines.push(row(
            i == app.cursor,
            area.width,
            vec![
                Span::raw(format!("{name:<36}")),
                Span::styled(value, Style::new().fg(SKY)),
            ],
        ));
    }
    lines.push(Line::default());
    lines.push(quiet(t("Folders and profiles are in the config file:")));
    lines.push(quiet(paths::config_file().display().to_string()));
    lines.push(Line::default());
    lines.push(error_line(app));
    text(frame, area, lines);
}

/// A short guide.
fn help(frame: &mut Frame, area: Rect, app: &App) {
    let area = panel(frame, area, t("Help"), TEXT);
    // Every line is translated on its own.
    let lines = vec![
        heading(t("Moving from Windows to Linux")),
        Line::raw(t(
            "1. On Windows, back up to another drive or to cloud storage.",
        )),
        Line::raw(t("2. Verify it, and keep the passphrase somewhere else.")),
        Line::raw(t(
            "3. Install Linux, get ditch-windows, and choose the same location.",
        )),
        Line::raw(t("4. Choose Restore, look at the preview, then confirm.")),
        quiet(t("The same steps work for a fresh Windows.")),
        Line::default(),
        heading(t("Good to know")),
        Line::raw(t("A preview never changes anything.")),
        Line::raw(t(
            "On Windows, run as administrator to include files that are open.",
        )),
        Line::raw(t(
            "Files that exist only in OneDrive are left out; they are already online.",
        )),
        Line::raw(t(
            "Browser passwords, licenses and drivers are never saved.",
        )),
        Line::default(),
        heading(t("Where things are")),
        Line::raw(tf(
            "Logs and checklists: {}",
            &[&super::worker::data_dir().display()],
        )),
        Line::raw(tf(
            "Guide and source: {}",
            &[&"github.com/mithun-srinivasan/ditch-windows"],
        )),
    ];
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .wrap(Wrap { trim: false })
            .scroll((app.cursor.min(20) as u16, 0)),
        area,
    );
}

/// A question in a box in the middle of the screen.
fn draw_popup(frame: &mut Frame, area: Rect, popup: &Popup) {
    let answer =
        |key: &str, label: &str| Line::from(vec![cap(key), Span::raw(format!(" {label}"))]);
    let (lines, color) = match popup {
        Popup::Confirm { text, .. } => (
            vec![
                Line::raw(text.clone()),
                Line::default(),
                Line::from(vec![
                    cap("y"),
                    Span::raw(format!(" {}    ", t("yes"))),
                    cap("n"),
                    Span::raw(format!(" {}", t("no"))),
                ]),
            ],
            RUST,
        ),
        Popup::Ask { path, .. } => (
            vec![
                Line::raw(t("This file is different from the one in the backup:")),
                Line::styled(
                    path.display().to_string(),
                    Style::new().add_modifier(Modifier::BOLD),
                ),
                Line::default(),
                answer("y", t("restore it, keep yours as .bak")),
                answer("n", t("keep yours")),
                answer("a", t("restore this and all others")),
                answer("s", t("keep this and all others")),
            ],
            WARN,
        ),
    };
    // Make the box as tall as its text needs once it is wrapped.
    let width = area.width.saturating_sub(8).clamp(20, 70);
    let inner = usize::from(width.saturating_sub(6)).max(1);
    let wrapped: usize = lines.iter().map(|l| l.width() / inner + 1).sum();
    let height = (wrapped as u16 + 4).min(area.height);
    let rect = Rect {
        x: area.x + (area.width - width.min(area.width)) / 2,
        y: area.y + (area.height - height) / 2,
        width: width.min(area.width),
        height,
    };
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .wrap(Wrap { trim: false })
            .block(
                Block::bordered()
                    .style(Style::new().fg(TEXT).bg(NAVY))
                    .border_type(BorderType::Rounded)
                    .border_style(Style::new().fg(color))
                    .padding(Padding::new(2, 2, 1, 1)),
            ),
        rect,
    );
}
