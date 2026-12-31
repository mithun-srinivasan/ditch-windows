//! Drawing only. Nothing here changes state.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, Clear, Gauge, Padding, Paragraph, Wrap};

use super::{App, HOME_MENU, Popup, Screen};
use crate::engine::State;
use crate::modules::describe;
use crate::paths;
use crate::storage;
use crate::util::{count, human_bytes, truncate};

// From rust-lang.org.
/// Title bar, cursor and progress.
const YELLOW: Color = Color::Rgb(255, 200, 50);
/// Background.
pub(super) const PURPLE: Color = Color::Rgb(46, 36, 89);
// From rustfoundation.org.
/// Border of questions that change something.
const RUST: Color = Color::Rgb(211, 69, 22);
/// Background of pop-ups and of the empty part of the progress bar.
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
    let width = full.width.min(WIDTH);
    let area = Rect {
        x: full.x + (full.width - width) / 2,
        width,
        ..full
    };
    let [head, body, foot] = Layout::vertical([
        Constraint::Length(3),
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
    frame.render_widget(Paragraph::new(keys(app)).fg(QUIET), foot);
    if let Some(popup) = &app.popup {
        draw_popup(frame, area, popup);
    }
}

/// The title, and where the backups are.
fn header(frame: &mut Frame, area: Rect, app: &App) {
    let mut title = vec![Span::styled(
        "ditch-windows",
        Style::new().add_modifier(Modifier::BOLD),
    )];
    if app.demo {
        title.push(Span::raw("  demo, all data is made up"));
    } else if app.unlocked {
        let place = truncate(&storage::redact(&app.config.repo_url), 60);
        title.push(Span::raw(format!("  {place}")));
    }
    frame.render_widget(Paragraph::new(Line::from(title)), area);
}

/// The key hints at the bottom.
fn keys(app: &App) -> &'static str {
    match app.screen {
        Screen::Location | Screen::Passphrase { .. } => {
            "enter continue   ctrl+u clear   esc back   ctrl+c quit"
        }
        Screen::Home => "↑↓ move   enter choose   b back up   r restore   v verify   q quit",
        Screen::PickBackup => "↑↓ move   space on/off   a all   enter back up   esc back",
        Screen::Restore => "↑↓ move   space on/off   a all   enter restore   esc back",
        Screen::Backups if app.backups.is_empty() => "esc back   q quit",
        Screen::Backups => "↑↓ move   enter preview   esc back   q quit",
        Screen::Busy => "esc stop",
        Screen::Report | Screen::Help => "↑↓ scroll   enter done   q quit",
        Screen::Settings => "↑↓ move   enter change   esc back   q quit",
    }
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
        .border_style(Style::new().fg(SKY))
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

/// An introduction, a text field, and room for an error.
fn form(frame: &mut Frame, area: Rect, app: &App, intro: Vec<Line<'static>>, value: &str) {
    let [top, input, bottom] = Layout::vertical([
        Constraint::Length(intro.len() as u16 + 1),
        Constraint::Length(3),
        Constraint::Min(1),
    ])
    .areas(area);
    text(frame, top, intro);
    field(frame, input, value);
    text(frame, bottom, vec![error_line(app)]);
}

/// Asks where backups should go.
fn location(frame: &mut Frame, area: Rect, app: &App) {
    let intro = vec![
        heading("Where should your backups go?"),
        Line::default(),
        Line::raw("Use another drive if you plan to reinstall Windows. A few examples:"),
        quiet("  E:                              a folder on a USB drive"),
        quiet("  D:\\Backups\\my-pc                 any folder"),
        quiet("  s3:s3.amazonaws.com/bucket/pc   S3 storage"),
        quiet("  rclone:gdrive:pc                anything rclone supports"),
    ];
    form(frame, area, app, intro, &app.input);
}

/// Asks for a passphrase: an existing one, a new one, or the new one again.
fn passphrase(frame: &mut Frame, area: Rect, app: &App, again: bool, new: bool) {
    let place = truncate(&storage::redact(&app.config.repo_url), 70);
    let intro = match (new, again) {
        (false, _) => vec![
            heading("Enter your backup passphrase"),
            Line::default(),
            quiet(format!("Location: {place}")),
            quiet("First time here? Type the passphrase you want to use."),
        ],
        (true, false) => vec![
            heading("Create a passphrase"),
            Line::default(),
            Line::raw(
                "There is no backup at this location yet. The passphrase encrypts everything.",
            ),
            Line::styled(
                "If you lose it, nobody can open the backup. Keep a copy away from this PC.",
                Style::new().fg(WARN),
            ),
        ],
        (true, true) => vec![
            heading("Type it once more"),
            Line::default(),
            Line::raw("This makes sure there is no typo."),
        ],
    };
    form(
        frame,
        area,
        app,
        intro,
        &"•".repeat(app.input.chars().count()),
    );
}

/// A row with a cursor bar.
fn row(selected: bool, spans: Vec<Span<'static>>) -> Line<'static> {
    let mut all = vec![Span::styled(
        if selected { "▌ " } else { "  " },
        Style::new().fg(YELLOW),
    )];
    all.extend(spans);
    let line = Line::from(all);
    if selected {
        line.add_modifier(Modifier::BOLD)
    } else {
        line
    }
}

/// The main menu, with the date of the last backup.
fn home(frame: &mut Frame, area: Rect, app: &App) {
    let mut lines = vec![match app.backups.first() {
        Some(b) => Line::from(vec![
            Span::styled("Last backup ", Style::new().add_modifier(Modifier::BOLD)),
            Span::raw(b.time.format("%A %e %B %Y, %H:%M").to_string()),
            Span::styled(
                format!("   {} in total", count(app.backups.len(), "backup")),
                Style::new().fg(QUIET),
            ),
        ]),
        None => Line::styled("No backups yet. Start with Back up.", Style::new().fg(WARN)),
    }];
    lines.push(Line::default());
    for (i, (name, about)) in HOME_MENU.iter().enumerate() {
        lines.push(row(
            i == app.cursor,
            vec![
                Span::raw(format!("{name:<12}")),
                Span::styled(*about, Style::new().fg(QUIET)),
            ],
        ));
    }
    text(frame, area, lines);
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
    let mut lines = vec![heading("What should be saved?"), Line::default()];
    for (i, p) in app.picks.iter().enumerate() {
        let (title, about) = describe(&p.name);
        let about = if p.name == "files" && !app.demo {
            app.config
                .profile(None)
                .map(|(_, p)| p.include_globs.join(", "))
                .unwrap_or_default()
        } else {
            about.to_string()
        };
        lines.push(row(
            i == app.cursor,
            vec![
                checkbox(p.on),
                Span::raw(format!("{title:<14}")),
                Span::styled(about, Style::new().fg(QUIET)),
            ],
        ));
    }
    lines.push(Line::default());
    lines.push(error_line(app));
    scrolled(frame, area, lines, app.cursor + 2);
}

/// Chooses which backup to look at.
fn backups(frame: &mut Frame, area: Rect, app: &App) {
    let mut lines = vec![heading("Choose a backup to preview"), Line::default()];
    if app.backups.is_empty() {
        lines.push(Line::raw(
            "There are no backups here yet. Go back and choose Back up.",
        ));
    }
    for (i, b) in app.backups.iter().enumerate() {
        lines.push(row(
            i == app.cursor,
            vec![
                Span::raw(b.time.format("%Y-%m-%d %H:%M   ").to_string()),
                Span::raw(format!("{:<18}", truncate(&b.hostname, 17))),
                Span::styled(b.id.clone(), Style::new().fg(QUIET)),
            ],
        ));
    }
    scrolled(frame, area, lines, app.cursor + 2);
}

/// The preview, and the choice of what to restore.
fn restore(frame: &mut Frame, area: Rect, app: &App) {
    let mut lines = Vec::new();
    if let Some(m) = &app.manifest {
        lines.push(heading(&format!(
            "Preview: {} from {}",
            m.hostname,
            m.started_utc
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
        )));
        lines.push(quiet("Nothing has been changed yet."));
        lines.push(Line::default());
    }
    let mut focus = 0;
    for (i, p) in app.previews.iter().enumerate() {
        if i == app.cursor {
            focus = lines.len();
        }
        let title = Span::raw(format!("{:<14}", describe(&p.name).0));
        let on = app.picks.get(i).is_some_and(|p| p.on);
        match &p.unavailable {
            Some(why) => lines.push(row(
                i == app.cursor,
                vec![
                    Span::styled(" -  ", Style::new().fg(QUIET)),
                    title,
                    Span::styled(why.clone(), Style::new().fg(WARN)),
                ],
            )),
            None => lines.push(row(
                i == app.cursor,
                vec![checkbox(on), title, Span::raw(p.details.clone())],
            )),
        }
        let indent = " ".repeat(20);
        if p.existing > 0 {
            lines.push(quiet(format!(
                "{indent}{} already on this PC",
                count(p.existing as usize, "file")
            )));
        }
        for note in &p.notes {
            lines.push(quiet(format!("{indent}{note}")));
        }
    }
    lines.push(Line::default());
    lines.push(quiet(format!("{}.", app.config.conflict_mode.explain())));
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
    let [top, bar, log] = Layout::vertical([
        Constraint::Length(work.steps.len() as u16 + 3),
        Constraint::Length(2),
        Constraint::Min(1),
    ])
    .areas(area);
    let title = if work.stopping {
        "Stopping and cleaning up".to_string()
    } else {
        work.title.clone()
    };
    let mut lines = vec![heading(&title), Line::default()];
    for (name, state) in &work.steps {
        let current = work.current.as_deref() == Some(name);
        lines.push(Line::from(vec![
            mark(*state, current),
            Span::raw(describe(name).0),
        ]));
    }
    text(frame, top, lines);
    if let Some(p) = &work.progress {
        let [gauge, _] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(bar);
        frame.render_widget(
            Gauge::default()
                .gauge_style(Style::new().fg(YELLOW).bg(NAVY))
                .ratio(p.fraction.clamp(0.0, 1.0))
                .label(format!(
                    "{:.0}%  {}, {}",
                    p.fraction.clamp(0.0, 1.0) * 100.0,
                    count(p.files as usize, "file"),
                    human_bytes(p.bytes)
                )),
            gauge,
        );
    }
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
    let color = if r.good { GOOD } else { WARN };
    let mut lines = vec![
        Line::styled(
            r.title.clone(),
            Style::new().fg(color).add_modifier(Modifier::BOLD),
        ),
        Line::default(),
    ];
    for (state, name, detail) in &r.lines {
        let mut spans = vec![mark(*state, false)];
        if !name.is_empty() {
            spans.push(Span::styled(
                format!("{:<14}", describe(name).0),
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
    let yes = |b: bool| if b { "yes" } else { "no" }.to_string();
    let rows = [
        (
            "Backup location",
            if app.demo {
                "a temporary demo folder".into()
            } else {
                truncate(&storage::redact(&app.config.repo_url), 54)
            },
        ),
        (
            "Existing files",
            app.config.conflict_mode.label().to_string(),
        ),
        ("Verify after backup", yes(app.config.verify_after_backup)),
        (
            "Reinstall exact app versions",
            yes(app.config.pin_app_versions),
        ),
    ];
    let mut lines = vec![heading("Settings"), Line::default()];
    for (i, (name, value)) in rows.into_iter().enumerate() {
        lines.push(row(
            i == app.cursor,
            vec![
                Span::raw(format!("{name:<30}")),
                Span::styled(value, Style::new().fg(SKY)),
            ],
        ));
    }
    lines.push(Line::default());
    lines.push(quiet("Folders and profiles are in the config file:"));
    lines.push(quiet(paths::config_file().display().to_string()));
    lines.push(Line::default());
    lines.push(error_line(app));
    text(frame, area, lines);
}

/// A short guide.
fn help(frame: &mut Frame, area: Rect, app: &App) {
    let lines = vec![
        heading("Moving to a fresh Windows"),
        Line::raw("1. Back up to another drive or to cloud storage."),
        Line::raw("2. Verify it, and keep the passphrase somewhere other than this PC."),
        Line::raw("3. Reinstall Windows, get ditch-windows, choose the same location."),
        Line::raw("4. Choose Restore, look at the preview, then confirm."),
        Line::default(),
        heading("Good to know"),
        Line::raw("A preview never changes anything."),
        Line::raw("Run as administrator to include files that are open in other apps."),
        Line::raw("Files that exist only in OneDrive are left out; they are already online."),
        Line::raw("Browser passwords, licenses and drivers are never saved."),
        Line::default(),
        heading("Where things are"),
        Line::raw(format!(
            "Logs and checklists: {}",
            super::worker::data_dir().display()
        )),
        Line::raw("Guide and source: github.com/mithun-srinivasan/ditch-windows"),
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
    let (lines, color) = match popup {
        Popup::Confirm { text, .. } => (
            vec![
                Line::raw(text.clone()),
                Line::default(),
                Line::from(vec![
                    "y".fg(SKY).bold(),
                    " yes    ".into(),
                    "n".fg(SKY).bold(),
                    " no".into(),
                ]),
            ],
            RUST,
        ),
        Popup::Ask { path, .. } => (
            vec![
                Line::raw("This file is different from the one in the backup:"),
                Line::styled(
                    path.display().to_string(),
                    Style::new().add_modifier(Modifier::BOLD),
                ),
                Line::default(),
                Line::raw("y  restore it, keep yours as .bak"),
                Line::raw("n  keep yours"),
                Line::raw("a  restore this and all others"),
                Line::raw("s  keep this and all others"),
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
