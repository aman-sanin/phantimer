use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{prelude::*, widgets::*};
use std::{io::stdout, time::Duration};

use crate::{ui as timer_ui, window};

#[derive(PartialEq)]
enum Focus {
    Input,
    Presets,
    Stopwatch,
    Clock,
    Pomodoro,
}

#[derive(PartialEq)]
enum PomoField {
    Work,
    ShortBreak,
    LongBreak,
    Rounds,
    Interval,
    StartButton,
}

impl PomoField {
    fn next(&self) -> Self {
        match self {
            PomoField::Work => PomoField::ShortBreak,
            PomoField::ShortBreak => PomoField::LongBreak,
            PomoField::LongBreak => PomoField::Rounds,
            PomoField::Rounds => PomoField::Interval,
            PomoField::Interval => PomoField::StartButton,
            PomoField::StartButton => PomoField::Work,
        }
    }

    fn prev(&self) -> Self {
        match self {
            PomoField::Work => PomoField::StartButton,
            PomoField::ShortBreak => PomoField::Work,
            PomoField::LongBreak => PomoField::ShortBreak,
            PomoField::Rounds => PomoField::LongBreak,
            PomoField::Interval => PomoField::Rounds,
            PomoField::StartButton => PomoField::Interval,
        }
    }
}

struct DashboardApp {
    input_text: String,
    presets: Vec<(String, String)>,
    selected_preset: usize,
    focus: Focus,
    ghost_mode: bool,
    pomo_field: PomoField,
    pomo_work: String,
    pomo_short: String,
    pomo_long: String,
    pomo_rounds: String,
    pomo_interval: String,
}

impl DashboardApp {
    fn new(config: &crate::config::Config) -> Self {
        let mut presets = Vec::new();
        if let Some(ref config_presets) = config.presets {
            for (k, v) in config_presets {
                presets.push((k.clone(), v.clone()));
            }
        }
        if presets.is_empty() {
            presets = vec![
                ("Pomodoro".to_string(), "25m".to_string()),
                ("Short Break".to_string(), "5m".to_string()),
                ("Long Break".to_string(), "15m".to_string()),
                ("Meeting".to_string(), "1h".to_string()),
                ("Standup".to_string(), "15m".to_string()),
            ];
        }

        let (w, s, l, r, i) = if let Some(ref pomo) = config.pomodoro {
            (
                pomo.work.clone().unwrap_or_else(|| "25m".to_string()),
                pomo.short_break.clone().unwrap_or_else(|| "5m".to_string()),
                pomo.long_break.clone().unwrap_or_else(|| "15m".to_string()),
                pomo.rounds.unwrap_or(4).to_string(),
                pomo.long_break_interval.unwrap_or(4).to_string(),
            )
        } else {
            ("25m".to_string(), "5m".to_string(), "15m".to_string(), "4".to_string(), "4".to_string())
        };

        Self {
            input_text: String::new(),
            presets,
            selected_preset: 0,
            focus: Focus::Input,
            ghost_mode: true,
            pomo_field: PomoField::Work,
            pomo_work: w,
            pomo_short: s,
            pomo_long: l,
            pomo_rounds: r,
            pomo_interval: i,
        }
    }

    fn next_preset(&mut self) {
        if self.selected_preset < self.presets.len() - 1 {
            self.selected_preset += 1;
        }
    }

    fn previous_preset(&mut self) {
        if self.selected_preset > 0 {
            self.selected_preset -= 1;
        }
    }
}

fn launch(
    ghost_mode: bool,
    time: Option<&str>,
    is_pomodoro: bool,
    is_stopwatch: bool,
    is_clock: bool,
    work: Option<&str>,
    short_break: Option<&str>,
    long_break: Option<&str>,
    rounds: Option<u32>,
    interval: Option<u32>,
    config: &crate::config::Config,
) -> Result<()> {
    disable_raw_mode()?;
    execute!(std::io::stdout(), LeaveAlternateScreen)?;
    if ghost_mode {
        let term = window::detect_terminal(None, config);
        window::spawn_ghost_window(
            &term,
            time,
            is_pomodoro,
            is_stopwatch,
            is_clock,
            work,
            short_break,
            long_break,
            rounds,
            interval,
            config,
        );
        Ok(())
    } else {
        crate::app::run(
            time,
            is_pomodoro,
            is_stopwatch,
            is_clock,
            work.map(str::to_string),
            short_break.map(str::to_string),
            long_break.map(str::to_string),
            rounds,
            interval,
            config,
        )
    }
}

pub fn run(config: &crate::config::Config) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = DashboardApp::new(config);

    loop {
        terminal.draw(|f| ui(f, &mut app))?;

        if event::poll(Duration::from_millis(250))? {
            if let Event::Key(key) = event::read()? {
                if key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(key.code, KeyCode::Char('g') | KeyCode::Char('G'))
                {
                    app.ghost_mode = !app.ghost_mode;
                    continue;
                }

                match app.focus {
                    // --- MODE A: INPUT BOX ---
                    Focus::Input => match key.code {
                        KeyCode::Enter => {
                            if !app.input_text.is_empty() {
                                return launch(
                                    app.ghost_mode,
                                    Some(&app.input_text),
                                    false,
                                    false,
                                    false,
                                    None,
                                    None,
                                    None,
                                    None,
                                    None,
                                    config,
                                );
                            }
                        }
                        KeyCode::Char(c) => app.input_text.push(c),
                        KeyCode::Backspace => {
                            app.input_text.pop();
                        }
                        KeyCode::Esc => break,
                        KeyCode::Tab | KeyCode::Down => app.focus = Focus::Presets,
                        _ => {}
                    },

                    // --- MODE B: PRESETS COLUMN ---
                    Focus::Presets => match key.code {
                        KeyCode::Up | KeyCode::Char('k') => app.previous_preset(),
                        KeyCode::Down | KeyCode::Char('j') => app.next_preset(),
                        KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => app.focus = Focus::Stopwatch,
                        KeyCode::BackTab => app.focus = Focus::Input,
                        KeyCode::Char('g') | KeyCode::Char('G') => app.ghost_mode = !app.ghost_mode,
                        KeyCode::Enter => {
                            let name = &app.presets[app.selected_preset].0;
                            let duration = &app.presets[app.selected_preset].1;
                            let is_pomo = name == "Pomodoro";
                            let r = config.pomodoro.as_ref().and_then(|p| p.rounds);
                            let i = config.pomodoro.as_ref().and_then(|p| p.long_break_interval);
                            return launch(
                                app.ghost_mode,
                                if is_pomo { None } else { Some(duration) },
                                is_pomo,
                                false,
                                false,
                                None,
                                None,
                                None,
                                r,
                                i,
                                config,
                            );
                        }
                        KeyCode::Esc | KeyCode::Char('q') => break,
                        _ => {}
                    },

                    // --- MODE C: STOPWATCH PANEL ---
                    Focus::Stopwatch => match key.code {
                        KeyCode::Enter => {
                            return launch(
                                app.ghost_mode,
                                None,
                                false,
                                true,
                                false,
                                None,
                                None,
                                None,
                                None,
                                None,
                                config,
                            );
                        }
                        KeyCode::Char('g') | KeyCode::Char('G') => app.ghost_mode = !app.ghost_mode,
                        KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => app.focus = Focus::Clock,
                        KeyCode::Left | KeyCode::Char('h') | KeyCode::BackTab => app.focus = Focus::Presets,
                        KeyCode::Right | KeyCode::Char('l') => app.focus = Focus::Pomodoro,
                        KeyCode::Up | KeyCode::Char('k') => app.focus = Focus::Input,
                        KeyCode::Esc | KeyCode::Char('q') => break,
                        _ => {}
                    },

                    // --- MODE D: CLOCK PANEL ---
                    Focus::Clock => match key.code {
                        KeyCode::Enter => {
                            return launch(
                                app.ghost_mode,
                                None,
                                false,
                                false,
                                true,
                                None,
                                None,
                                None,
                                None,
                                None,
                                config,
                            );
                        }
                        KeyCode::Char('g') | KeyCode::Char('G') => app.ghost_mode = !app.ghost_mode,
                        KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => app.focus = Focus::Stopwatch,
                        KeyCode::Left | KeyCode::Char('h') => app.focus = Focus::Presets,
                        KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => app.focus = Focus::Pomodoro,
                        KeyCode::Esc | KeyCode::Char('q') => break,
                        _ => {}
                    },

                    // --- MODE E: POMODORO COLUMN ---
                    Focus::Pomodoro => match key.code {
                        KeyCode::Up | KeyCode::Char('k') => app.pomo_field = app.pomo_field.prev(),
                        KeyCode::Down | KeyCode::Char('j') => app.pomo_field = app.pomo_field.next(),
                        KeyCode::Left | KeyCode::Char('h') => app.focus = Focus::Stopwatch,
                        KeyCode::Enter => {
                            let rounds: Option<u32> = app.pomo_rounds.parse().ok();
                            let interval: Option<u32> = app.pomo_interval.parse().ok();
                            return launch(
                                app.ghost_mode,
                                None,
                                true,
                                false,
                                false,
                                Some(&app.pomo_work),
                                Some(&app.pomo_short),
                                Some(&app.pomo_long),
                                rounds,
                                interval,
                                config,
                            );
                        }
                        KeyCode::Esc | KeyCode::Char('q') => break,
                        KeyCode::Tab => app.focus = Focus::Input,
                        KeyCode::BackTab => app.focus = Focus::Clock,
                        KeyCode::Char(c) => {
                            match app.pomo_field {
                                PomoField::Work => app.pomo_work.push(c),
                                PomoField::ShortBreak => app.pomo_short.push(c),
                                PomoField::LongBreak => app.pomo_long.push(c),
                                PomoField::Rounds => {
                                    if c.is_ascii_digit() {
                                        app.pomo_rounds.push(c);
                                    }
                                }
                                PomoField::Interval => {
                                    if c.is_ascii_digit() {
                                        app.pomo_interval.push(c);
                                    }
                                }
                                PomoField::StartButton => {}
                            }
                        }
                        KeyCode::Backspace => {
                            match app.pomo_field {
                                PomoField::Work => { app.pomo_work.pop(); }
                                PomoField::ShortBreak => { app.pomo_short.pop(); }
                                PomoField::LongBreak => { app.pomo_long.pop(); }
                                PomoField::Rounds => { app.pomo_rounds.pop(); }
                                PomoField::Interval => { app.pomo_interval.pop(); }
                                PomoField::StartButton => {}
                            }
                        }
                        _ => {}
                    },
                }
            }
        }
    }

    disable_raw_mode()?;
    execute!(std::io::stdout(), LeaveAlternateScreen)?;
    Ok(())
}

fn ui(f: &mut Frame, app: &mut DashboardApp) {
    let area = f.area();

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header
            Constraint::Length(3), // Input
            Constraint::Min(0),    // Columns
            Constraint::Length(1), // Footer
        ])
        .split(area);

    // --- 1. HEADER ---
    let now_time = timer_ui::current_local_time_str();
    let now_date = timer_ui::current_local_date_str();
    let header_block = Block::default().borders(Borders::ALL);
    let header_inner = header_block.inner(chunks[0]);
    f.render_widget(header_block, chunks[0]);

    let ghost_badge = if app.ghost_mode {
        Line::from(vec![
            Span::styled(
                " Ghost: ON ",
                Style::default()
                    .bg(Color::Cyan)
                    .fg(Color::Black)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" [Ctrl+G]", Style::default().fg(Color::DarkGray)),
        ])
    } else {
        Line::from(vec![
            Span::styled(
                " Ghost: OFF ",
                Style::default()
                    .bg(Color::Yellow)
                    .fg(Color::Black)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" [Ctrl+G]", Style::default().fg(Color::DarkGray)),
        ])
    };

    if header_inner.width >= 52 {
        let header_cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(22), // Ghost mode toggle
                Constraint::Min(0),     // Title
                Constraint::Length(22), // Live clock
            ])
            .split(header_inner);

        f.render_widget(Paragraph::new(ghost_badge), header_cols[0]);
        f.render_widget(
            Paragraph::new("PHANTIMER")
                .style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )
                .alignment(Alignment::Center),
            header_cols[1],
        );
        f.render_widget(
            Paragraph::new(now_time.as_str())
                .style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )
                .alignment(Alignment::Right),
            header_cols[2],
        );
    } else {
        let compact_ghost = if app.ghost_mode {
            Span::styled(
                "G:ON",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(
                "G:OFF",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            )
        };
        let header_cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(6),
                Constraint::Min(0),
                Constraint::Length(9),
            ])
            .split(header_inner);

        f.render_widget(Paragraph::new(compact_ghost), header_cols[0]);
        f.render_widget(
            Paragraph::new("PHANTIMER")
                .style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )
                .alignment(Alignment::Center),
            header_cols[1],
        );
        f.render_widget(
            Paragraph::new(now_time.as_str())
                .style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )
                .alignment(Alignment::Right),
            header_cols[2],
        );
    }

    // --- 2. INPUT BOX ---
    let input_style = match app.focus {
        Focus::Input => Style::default().fg(Color::Cyan),
        _ => Style::default().fg(Color::DarkGray),
    };

    let input = Paragraph::new(app.input_text.as_str())
        .style(match app.focus {
            Focus::Input => Style::default().fg(Color::White),
            _ => Style::default().fg(Color::DarkGray),
        })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Custom Duration ")
                .border_style(input_style),
        );
    f.render_widget(input, chunks[1]);

    // --- 3. MIDDLE AREA (Dynamically divided according to size) ---
    let (presets_area, stopwatch_area, clock_area, pomodoro_area) = if area.width >= 72 {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(28), // Presets
                Constraint::Percentage(34), // Stopwatch + Clock
                Constraint::Percentage(38), // Custom Pomodoro
            ])
            .split(chunks[2]);
        let mid_rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Percentage(50), // Stopwatch
                Constraint::Percentage(50), // Clock
            ])
            .split(cols[1]);
        (cols[0], mid_rows[0], mid_rows[1], cols[2])
    } else {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(45),
                Constraint::Percentage(55),
            ])
            .split(chunks[2]);

        let presets_count = app.presets.len() as u16;
        let presets_h = (presets_count + 2).min(chunks[2].height / 3);
        let left_rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(presets_h),
                Constraint::Fill(1),
                Constraint::Fill(1),
            ])
            .split(cols[0]);

        (left_rows[0], left_rows[1], left_rows[2], cols[1])
    };

    // --- PRESETS LIST ---
    let items: Vec<ListItem> = app
        .presets
        .iter()
        .map(|(name, time)| {
            let content = format!("{:<15} ({})", name, time);
            ListItem::new(content)
        })
        .collect();

    let presets_style = match app.focus {
        Focus::Presets => Style::default().fg(Color::Cyan),
        _ => Style::default().fg(Color::DarkGray),
    };

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Presets ")
                .border_style(presets_style),
        )
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol(">> ");

    let mut state = ListState::default();
    state.select(Some(app.selected_preset));
    f.render_stateful_widget(list, presets_area, &mut state);

    // --- STOPWATCH PANEL ---
    let sw_style = match app.focus {
        Focus::Stopwatch => Style::default().fg(Color::Cyan),
        _ => Style::default().fg(Color::DarkGray),
    };

    let sw_block = Block::default()
        .borders(Borders::ALL)
        .title(" Stopwatch ")
        .border_style(sw_style);

    let sw_inner_area = sw_block.inner(stopwatch_area);
    f.render_widget(sw_block, stopwatch_area);

    let sw_btn_field_style = if app.focus == Focus::Stopwatch {
        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let sw_btn_style = if app.focus == Focus::Stopwatch {
        Style::default().bg(Color::Cyan).fg(Color::Black).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::White)
    };

    let sw_button = Paragraph::new(" [ Start Stopwatch ] ")
        .alignment(Alignment::Center)
        .style(sw_btn_style)
        .block(Block::default().borders(Borders::ALL).border_style(sw_btn_field_style));

    if sw_inner_area.height >= 7 {
        let sw_layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1), // Subtitle
                Constraint::Length(1), // Spacer
                Constraint::Length(1), // Feature 1
                Constraint::Length(1), // Feature 2
                Constraint::Length(1), // Feature 3
                Constraint::Min(1),    // Flexible Spacer
                Constraint::Length(3), // Start Button
            ])
            .split(sw_inner_area);

        let sw_desc = Paragraph::new("⏱ Real-Time Task Tracker")
            .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD))
            .alignment(Alignment::Center);
        f.render_widget(sw_desc, sw_layout[0]);

        let f1 = Paragraph::new(" • Count up from 00:00").style(Style::default().fg(Color::DarkGray));
        let f2 = Paragraph::new(" • [Space] Pause / Resume").style(Style::default().fg(Color::DarkGray));
        let f3 = Paragraph::new(" • [Shift+R] Reset to 00:00").style(Style::default().fg(Color::DarkGray));
        f.render_widget(f1, sw_layout[2]);
        f.render_widget(f2, sw_layout[3]);
        f.render_widget(f3, sw_layout[4]);

        f.render_widget(sw_button, sw_layout[6]);
    } else {
        let sw_layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1), // Description
                Constraint::Min(0),    // Spacer
                Constraint::Length(3), // Start Button
            ])
            .split(sw_inner_area);

        let sw_desc = Paragraph::new("Count up from 00:00")
            .style(Style::default().fg(Color::DarkGray))
            .alignment(Alignment::Center);
        f.render_widget(sw_desc, sw_layout[0]);
        f.render_widget(sw_button, sw_layout[2]);
    }

    // --- CLOCK PANEL ---
    let clock_style = match app.focus {
        Focus::Clock => Style::default().fg(Color::Cyan),
        _ => Style::default().fg(Color::DarkGray),
    };

    let clock_block = Block::default()
        .borders(Borders::ALL)
        .title(" Clock ")
        .border_style(clock_style);

    let clock_inner_area = clock_block.inner(clock_area);
    f.render_widget(clock_block, clock_area);

    let clock_btn_field_style = if app.focus == Focus::Clock {
        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let clock_btn_style = if app.focus == Focus::Clock {
        Style::default().bg(Color::Cyan).fg(Color::Black).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::White)
    };

    let clock_button = Paragraph::new(" [ Start Clock ] ")
        .alignment(Alignment::Center)
        .style(clock_btn_style)
        .block(Block::default().borders(Borders::ALL).border_style(clock_btn_field_style));

    if clock_inner_area.height >= 6 {
        let clock_layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1), // Current time
                Constraint::Length(1), // Current date
                Constraint::Min(0),    // Flexible Spacer
                Constraint::Length(3), // Start Button
            ])
            .split(clock_inner_area);

        f.render_widget(
            Paragraph::new(now_time.as_str())
                .style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )
                .alignment(Alignment::Center),
            clock_layout[0],
        );
        f.render_widget(
            Paragraph::new(now_date.as_str())
                .style(Style::default().fg(Color::DarkGray))
                .alignment(Alignment::Center),
            clock_layout[1],
        );
        f.render_widget(clock_button, clock_layout[3]);
    } else {
        let clock_layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1), // Current time
                Constraint::Min(0),    // Spacer
                Constraint::Length(3), // Start Button
            ])
            .split(clock_inner_area);

        f.render_widget(
            Paragraph::new(now_time.as_str())
                .style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )
                .alignment(Alignment::Center),
            clock_layout[0],
        );
        f.render_widget(clock_button, clock_layout[2]);
    }

    // --- CUSTOM POMODORO PANEL ---
    let pomo_style = match app.focus {
        Focus::Pomodoro => Style::default().fg(Color::Cyan),
        _ => Style::default().fg(Color::DarkGray),
    };

    let pomo_block = Block::default()
        .borders(Borders::ALL)
        .title(" Custom Pomodoro ")
        .border_style(pomo_style);
    
    let pomo_inner_area = pomo_block.inner(pomodoro_area);
    f.render_widget(pomo_block, pomodoro_area);

    let pomo_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Work
            Constraint::Length(1), // Short Break
            Constraint::Length(1), // Long Break
            Constraint::Length(1), // Total Rounds
            Constraint::Length(1), // Long Break Int
            Constraint::Min(1),    // Flexible Spacer
            Constraint::Length(3), // Start Button
        ])
        .split(pomo_inner_area);

    let draw_line = |f: &mut Frame, area: Rect, label: &str, val: &str, field: PomoField, current_field: &PomoField, focus: &Focus| {
        let is_selected = *focus == Focus::Pomodoro && field == *current_field;
        let prefix = if is_selected { ">> " } else { "   " };
        let style = if is_selected {
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let text = format!("{}{:<18} {}", prefix, label, val);
        f.render_widget(Paragraph::new(text).style(style), area);
    };

    draw_line(f, pomo_layout[0], "Work Duration:", &app.pomo_work, PomoField::Work, &app.pomo_field, &app.focus);
    draw_line(f, pomo_layout[1], "Short Break:", &app.pomo_short, PomoField::ShortBreak, &app.pomo_field, &app.focus);
    draw_line(f, pomo_layout[2], "Long Break:", &app.pomo_long, PomoField::LongBreak, &app.pomo_field, &app.focus);
    draw_line(f, pomo_layout[3], "Total Rounds:", &app.pomo_rounds, PomoField::Rounds, &app.pomo_field, &app.focus);
    draw_line(f, pomo_layout[4], "Long Break Int:", &app.pomo_interval, PomoField::Interval, &app.pomo_field, &app.focus);

    // Start Button
    let button_field_style = if app.focus == Focus::Pomodoro && app.pomo_field == PomoField::StartButton {
        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let button_style = if app.focus == Focus::Pomodoro && app.pomo_field == PomoField::StartButton {
        Style::default().bg(Color::Cyan).fg(Color::Black).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::White)
    };
    
    let start_button = Paragraph::new(" [ Start Pomodoro ] ")
        .alignment(Alignment::Center)
        .style(button_style)
        .block(Block::default().borders(Borders::ALL).border_style(button_field_style));
    f.render_widget(start_button, pomo_layout[6]);

    // --- 4. FOOTER ---
    let help_text = match app.focus {
        Focus::Input => "Type duration • <Enter> Start • <Ctrl+G> Ghost • <Tab> Presets",
        Focus::Presets => "↑/↓ Nav • <Enter> Select • ←/→ Col • [g] Ghost • <Tab> Stopwatch",
        Focus::Stopwatch => "<Enter> Start • ↓ Clock • ←/→ Col • [g] Ghost • <Tab> Clock",
        Focus::Clock => "<Enter> Start Clock • ↑ Stopwatch • ←/→ Col • [g] Ghost • <Tab> Pomodoro",
        Focus::Pomodoro => match app.pomo_field {
            PomoField::StartButton => "↑/↓ Nav • <Enter> Start • <Ctrl+G> Ghost • <Tab> Input",
            _ => "Type value • <Enter> Start • ↑/↓ Nav • <Ctrl+G> Ghost",
        }
    };
    let footer = Paragraph::new(help_text).style(Style::default().fg(Color::DarkGray));
    f.render_widget(footer, chunks[3]);
}
