//! Terminal viewport. Keep glyph origins aligned to the measured monospace grid.
use crate::{
    Message,
    config::{Config, Palette},
    core::Session,
};
use alacritty_terminal::{
    grid::{Dimensions, Indexed, Scroll},
    index::{Column, Line, Point as CellPoint, Side},
    selection::{Selection, SelectionType},
    term::{
        TermDamage, TermMode,
        cell::{Cell, Flags},
        color::Colors,
    },
    vte::ansi::{Color as Ansi, CursorShape, NamedColor},
};
use iced::{
    Color, Element, Event, Fill, Length, Pixels, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, InputMethod, Layout, Shell, Text, Widget, input_method, layout, mouse, renderer,
        renderer::Renderer as _,
        text::{self, Paragraph as _, Renderer as _},
        widget::{Tree, tree},
    },
    alignment, font, keyboard, window,
};
use std::time::{Duration, Instant};

pub fn view<'a>(
    id: usize,
    session: &'a Session,
    config: &'a Config,
    focused: bool,
    theme: Option<&'a str>,
    lens: bool,
    suggestion: &'a str,
) -> Element<'a, Message> {
    Element::new(Grid {
        id,
        session,
        config,
        focused,
        theme,
        lens,
        suggestion,
        preview: false,
    })
}

pub fn preview<'a>(shell: &'a crate::Shell, config: &'a Config) -> Element<'a, Message> {
    Element::new(Grid {
        id: 0,
        session: &shell.session,
        config,
        focused: false,
        theme: shell.theme.as_deref(),
        lens: false,
        suggestion: "",
        preview: true,
    })
}
struct Grid<'a> {
    suggestion: &'a str,
    lens: bool,
    preview: bool,
    id: usize,
    session: &'a Session,
    config: &'a Config,
    focused: bool,
    theme: Option<&'a str>,
}

#[derive(Default)]
struct State {
    snapshot: std::cell::RefCell<Snapshot>,
    dimensions: Option<(usize, usize, usize)>,
    metrics: Option<Metrics>,
    modifiers: keyboard::Modifiers,
    held: Option<u8>,
    click: Option<mouse::Click>,
    scroll: f32,
    easing: Option<(f32, Instant)>,
    preedit: Option<input_method::Preedit>,
    cursor: Option<(Point, Point, Instant)>,
}

// Only the visible rows are retained. Thumbnails never consume terminal damage.
#[derive(Default)]
struct Snapshot {
    viewport: Option<(usize, i32, usize, usize)>,
    rows: Vec<Vec<Cell>>,
    used: Vec<usize>,
}

fn glyph_font(c: char, base: iced::Font) -> iced::Font {
    match c as u32 {
        0x1f000..=0x1faff => iced::Font::with_name("Noto Color Emoji"),
        0xe000..=0xf8ff | 0xf0000..=0x10fffd => {
            if let font::Family::Name(name) = base.family
                && name.contains("Nerd")
            {
                return base;
            }
            iced::Font::with_name("Symbols Nerd Font Mono")
        }
        _ => base,
    }
}

struct Metrics {
    family: String,
    format: Text<&'static str>,
    width: f32,
    height: f32,
}
impl Metrics {
    fn new(config: &Config) -> Self {
        let size = config.font.size;
        let height = (size * config.font.line_height).ceil();
        let format = Text {
            content: "M",
            size: Pixels(size),
            bounds: Size::INFINITE,
            font: crate::fonts::font_for(&config.font.family),
            line_height: text::LineHeight::Absolute(Pixels(height)),
            align_x: text::Alignment::Left,
            align_y: alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        };
        let width = <Renderer as text::Renderer>::Paragraph::with_text(format)
            .min_width()
            .max(1.);
        Self {
            family: config.font.family.clone(),
            format,
            width,
            height,
        }
    }
    fn point(&self, origin: Point, cell: CellPoint, offset: usize) -> Point {
        Point::new(
            origin.x + cell.column.0 as f32 * self.width,
            origin.y + (cell.line.0 + offset as i32) as f32 * self.height,
        )
    }
}

fn color(value: Ansi, colors: &Colors, palette: &Palette) -> Color {
    let i = match value {
        Ansi::Spec(rgb) => return Color::from_rgb8(rgb.r, rgb.g, rgb.b),
        Ansi::Named(n) => n as usize,
        Ansi::Indexed(i) => usize::from(i),
    };
    if let Some(rgb) = colors[i] {
        return Color::from_rgb8(rgb.r, rgb.g, rgb.b);
    }
    match i {
        0..16 => palette.ansi[i],
        16..232 => {
            let n = i - 16;
            let level = |v: usize| [0, 95, 135, 175, 215, 255][v % 6];
            Color::from_rgb8(level(n / 36), level(n / 6), level(n))
        }
        232..=255 => {
            let v = ((i - 232) * 10 + 8) as u8;
            Color::from_rgb8(v, v, v)
        }
        257 => palette.background,
        258 => palette.accent,
        259..=266 => palette.ansi[i - 259].scale_alpha(0.6),
        268 => palette.foreground.scale_alpha(0.6),
        _ => palette.foreground,
    }
}

impl Grid<'_> {
    // The terminal always scrolls immediately. Ease the visual offset back to zero.
    fn residual(&self, state: &State) -> f32 {
        let Some((delta, start)) = state.easing else {
            return 0.;
        };
        if self.config.reduced() || !self.config.motion.smooth_scroll {
            return 0.;
        }
        let duration = (self.config.motion.spring * 0.35).clamp(0.05, 0.35);
        delta
            * (1. - start.elapsed().as_secs_f32() / duration)
                .max(0.)
                .powi(3)
    }
}

impl Widget<Message, Theme, Renderer> for Grid<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Fill, Fill)
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn layout(&mut self, tree: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        if state.metrics.as_ref().is_none_or(|m| {
            m.family != self.config.font.family
                || m.format.size.0 != self.config.font.size
                || m.height != (self.config.font.size * self.config.font.line_height).ceil()
        }) {
            state.metrics = Some(Metrics::new(self.config));
            state.cursor = None;
        }
        layout::atomic(limits, Fill, Fill)
    }
    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if !self.preview && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        if self.preview {
            return;
        }
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let Some(m) = &state.metrics else { return };
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let cols = ((bounds.width / m.width) as usize).max(2);
                let rows = ((bounds.height / m.height) as usize).max(1);
                if state.dimensions != Some((self.id, cols, rows)) {
                    state.dimensions = Some((self.id, cols, rows));
                    state.cursor = None;
                    state.easing = None;
                    shell.publish(Message::Resize(self.id, cols, rows));
                }
                if self.residual(state).abs() > 0.01 {
                    shell.request_redraw();
                } else {
                    state.easing = None;
                }
                if !self.focused {
                    state.cursor = None;
                    return;
                }
                let term = self.session.term.lock().unwrap();
                let content = term.renderable_content();
                let target = m.point(
                    bounds.position(),
                    content.cursor.point,
                    content.display_offset,
                );
                shell.request_input_method(&InputMethod::Enabled {
                    cursor: Rectangle::new(target, Size::new(m.width, m.height)),
                    purpose: input_method::Purpose::Terminal,
                    preedit: state.preedit.as_ref().map(input_method::Preedit::as_ref),
                });
                if content.cursor.shape == CursorShape::Hidden || !bounds.contains(target) {
                    state.cursor = None;
                    return;
                }
                let (from, to, start) = *state.cursor.get_or_insert((target, target, *now));
                if target != to {
                    state.cursor = Some((to, target, *now))
                }
                let age = if target != to {
                    0.
                } else {
                    now.saturating_duration_since(start).as_secs_f32()
                };
                if !self.config.reduced() {
                    if self.config.cursor.glide && (from != target || target != to) && age < 0.12 {
                        shell.request_redraw();
                    } else if self.config.cursor.blink != "off" && age < 4.0 {
                        shell.request_redraw_at(
                            *now + Duration::from_millis(if self.config.cursor.blink == "hard" {
                                500
                            } else {
                                32
                            }),
                        );
                    }
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { .. }) => state.easing = None,
            Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) => state.modifiers = *mods,
            Event::InputMethod(event) if self.focused => {
                state.preedit = match event {
                    input_method::Event::Preedit(content, selection) => {
                        Some(input_method::Preedit {
                            content: content.clone(),
                            selection: selection.clone(),
                            text_size: Some(m.format.size),
                        })
                    }
                    input_method::Event::Commit(s) => {
                        shell.publish(Message::Ime(self.id, s.clone()));
                        None
                    }
                    _ => None,
                };
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Mouse(event) => {
                if self.lens
                    && matches!(
                        event,
                        mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft
                    )
                {
                    shell.request_redraw();
                }
                self.mouse(state, bounds, cursor, *event, shell)
            }
            _ => {}
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let Some(m) = &state.metrics else { return };
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let palette = self
            .config
            .palette_for(self.theme.unwrap_or(&self.config.theme.name));
        let residual = self.residual(state);
        let mut snapshot = state.snapshot.borrow_mut();
        let mut term = self.session.term.lock().unwrap();
        let columns = term.columns();
        let lines = term.screen_lines();
        let offset = term.grid().display_offset() as i32;
        let first = (-offset + residual.floor() as i32).max(term.topmost_line().0);
        let count = (lines + usize::from(residual != 0.)).min((lines as i32 - first) as usize);
        let key = Some((self.id, first, count, columns));
        let refresh = self.preview || snapshot.viewport != key || residual != 0.;
        snapshot.viewport = if self.preview || residual != 0. {
            None
        } else {
            key
        };
        snapshot.rows.resize_with(count, Vec::new);
        snapshot.used.resize(count, 0);
        let mut save = |i: usize, cells: &[Cell]| {
            cells.clone_into(&mut snapshot.rows[i]);
            snapshot.used[i] = cells
                .iter()
                .rposition(|c| c != &Cell::default())
                .map_or(0, |n| n + 1);
        };
        // Damage iterators borrow the terminal. Gather indices before copying rows.
        let partial = if refresh {
            None
        } else {
            match term.damage() {
                TermDamage::Full => None,
                TermDamage::Partial(rows) => Some(rows.map(|r| r.line).collect::<Vec<_>>()),
            }
        };
        if let Some(rows) = partial {
            for i in rows {
                save(i, &term.grid()[Line(first + i as i32)][..]);
            }
        } else {
            for i in 0..count {
                save(i, &term.grid()[Line(first + i as i32)][..]);
            }
        }
        if !self.preview {
            term.reset_damage();
        }
        let content = term.renderable_content();
        let (selection, caret, colors, mode) = (
            content.selection,
            content.cursor,
            *content.colors,
            content.mode,
        );
        drop(term);
        // A thumbnail mirrors the rendered cells without ever resizing the underlying PTY.
        let scaled;
        let m = if self.preview {
            let ratio = (bounds.width / (columns as f32 * m.width))
                .min(bounds.height / (lines as f32 * m.height));
            scaled = Metrics {
                family: m.family.clone(),
                width: m.width * ratio,
                height: m.height * ratio,
                format: Text {
                    size: Pixels(m.format.size.0 * ratio),
                    line_height: text::LineHeight::Absolute(Pixels(m.height * ratio)),
                    ..m.format
                },
            };
            &scaled
        } else {
            m
        };
        let mut run = String::new();
        let mut origin = Point::ORIGIN;
        let mut previous = Color::TRANSPARENT;
        let mut face = m.format.font;
        let mut next = None;
        let flush = |renderer: &mut Renderer, run: &mut String, origin: Point, face, fg| {
            if !run.is_empty() {
                // The software backend tests the clip rectangle for every run.
                // Limit it to this row and allow overhang for italic glyphs.
                let width = if run.is_ascii() {
                    (run.len() as f32 + 0.5) * m.width
                } else {
                    clip.width + m.width
                };
                let region = Rectangle::new(
                    Point::new(origin.x - 2., origin.y - 2.),
                    Size::new(width + 4., m.height + 4.),
                );
                let Some(local) = clip.intersection(&region) else {
                    run.clear();
                    return;
                };
                renderer.fill_text(
                    Text {
                        font: face,
                        shaping: if !self.config.font.ligatures && run.is_ascii() {
                            text::Shaping::Basic
                        } else {
                            text::Shaping::Advanced
                        },
                        bounds: Size::new(width, m.height + 1.),
                        ..m.format.with_content(std::mem::take(run))
                    },
                    origin,
                    fg,
                    local,
                );
            }
        };
        let rect = |renderer: &mut Renderer, pos: Point, w, h, color: Color| {
            if let Some(bounds) = Rectangle::new(pos, Size::new(w, h)).intersection(&clip) {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds,
                        ..Default::default()
                    },
                    color,
                );
            }
        };
        let mut top = bounds.position();
        top.y -= residual * m.height;
        for (i, row) in snapshot.rows.iter().enumerate() {
            let used = if selection.is_some() || colors[NamedColor::Background].is_some() {
                columns
            } else {
                snapshot.used[i]
            };
            for (j, data) in row[..used].iter().enumerate() {
                let cell = Indexed {
                    point: CellPoint::new(Line(first + i as i32), Column(j)),
                    cell: data,
                };
                let flags = cell.flags;
                if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                    continue;
                }
                let pos = m.point(top, cell.point, offset as usize);
                let width = if flags.contains(Flags::WIDE_CHAR) {
                    2. * m.width
                } else {
                    m.width
                };
                let mut fg = color(cell.fg, &colors, &palette);
                let mut bg = color(cell.bg, &colors, &palette);
                if flags.contains(Flags::INVERSE) {
                    std::mem::swap(&mut fg, &mut bg)
                }
                if flags.contains(Flags::INVERSE)
                    || cell.bg != Ansi::Named(NamedColor::Background)
                    || colors[NamedColor::Background].is_some()
                {
                    rect(renderer, pos, width, m.height, bg);
                }
                if selection.as_ref().is_some_and(|s| s.contains(cell.point)) {
                    rect(
                        renderer,
                        pos,
                        width,
                        m.height,
                        palette.accent.scale_alpha(0.4),
                    );
                }
                if flags.contains(Flags::HIDDEN) {
                    continue;
                }
                if flags.contains(Flags::DIM) {
                    fg = fg.scale_alpha(0.6)
                }
                if flags.intersects(Flags::ALL_UNDERLINES) || cell.hyperlink().is_some() {
                    rect(
                        renderer,
                        Point::new(pos.x, pos.y + m.height - 2.),
                        width,
                        1.,
                        fg,
                    );
                }
                if flags.contains(Flags::STRIKEOUT) {
                    rect(
                        renderer,
                        Point::new(pos.x, pos.y + m.height / 2.),
                        width,
                        1.,
                        fg,
                    );
                }
                if cell.c == ' ' && cell.zerowidth().is_none() {
                    continue;
                }
                let mut font = glyph_font(cell.c, m.format.font);
                if flags.contains(Flags::BOLD) {
                    font.weight = font::Weight::Bold
                }
                if flags.contains(Flags::ITALIC) {
                    font.style = font::Style::Italic
                }
                // Batch adjacent ASCII of one style; start a fresh run at fallback glyphs.
                let batch = cell.c.is_ascii() && cell.zerowidth().is_none();
                let joined = run.ends_with('\u{200d}') && origin.y == pos.y;
                if !joined && (!batch || next != Some(cell.point) || font != face || previous != fg)
                {
                    flush(renderer, &mut run, origin, face, previous);
                    face = font;
                    previous = fg;
                    origin = pos;
                }
                run.push(cell.c);
                if let Some(chars) = cell.zerowidth() {
                    run.extend(chars)
                }
                next = batch.then(|| CellPoint::new(cell.point.line, cell.point.column + 1));
            }
        }
        flush(renderer, &mut run, origin, face, previous);
        if self.focused
            && let Some((from, to, start)) = state.cursor
        {
            if !self.suggestion.is_empty()
                && offset == 0
                && !mode.contains(TermMode::ALT_SCREEN)
                && caret.shape != CursorShape::Hidden
                && selection.is_none()
                && let Some(row) = snapshot.rows.get((caret.point.line.0 - first) as usize)
                && row[caret.point.column.0..].iter().all(|c| c.c == ' ')
            {
                renderer.fill_text(
                    Text {
                        bounds: Size::new(clip.width, m.height + 1.),
                        ..m.format.with_content(
                            self.suggestion
                                .chars()
                                .take(columns - caret.point.column.0)
                                .collect(),
                        )
                    },
                    m.point(top, caret.point, 0),
                    palette.foreground.scale_alpha(0.45),
                    clip,
                );
            }
            let t = start.elapsed().as_secs_f32();
            let mut pos = to;
            let mut alpha = 1.;
            if !self.config.reduced() {
                if self.config.cursor.glide && t < 0.12 {
                    pos = to + (from - to) * (1. - t / 0.12).powi(3);
                }
                if t < 4. {
                    alpha = match self.config.cursor.blink.as_str() {
                        "fade" => 0.6 + 0.4 * (t * std::f32::consts::TAU).cos(),
                        "hard" if t.fract() > 0.5 => 0.,
                        _ => 1.,
                    }
                }
            }
            let tint = color(Ansi::Named(NamedColor::Cursor), &colors, &palette).scale_alpha(alpha);
            let shape = match caret.shape {
                CursorShape::Beam => "bar",
                CursorShape::Underline => "underline",
                _ => &self.config.cursor.style,
            };
            match shape {
                "bar" => rect(renderer, pos, 2., m.height, tint),
                "underline" => rect(
                    renderer,
                    Point::new(pos.x, pos.y + m.height - 2.),
                    m.width,
                    2.,
                    tint,
                ),
                _ => rect(renderer, pos, m.width, m.height, tint.scale_alpha(0.65)),
            }
        }
        // Draw a magnified slice of the row under the pointer without reflowing the shell.
        if self.lens
            && let Some(at) = cursor.position_in(bounds)
        {
            let row = ((at.y / m.height + residual) as usize).min(lines - 1);
            let line = Line(row as i32 - offset);
            let width = m.width * 2.;
            let n = (((bounds.width - 20.).min(510.) / width) as usize).min(columns);
            if n == 0 || bounds.height < m.height * 2. + 14. {
                return;
            }
            let start = ((at.x / m.width) as usize)
                .saturating_sub(n / 2)
                .min(columns - n);
            let w = width * n as f32 + 18.;
            let h = m.height * 2. + 12.;
            let x = bounds.x + (at.x - w / 2.).clamp(0., bounds.width - w);
            let y = bounds.y
                + if at.y > h + 16. {
                    at.y - h - 12.
                } else {
                    (at.y + 20.).min(bounds.height - h)
                };
            let lens = Rectangle::new(Point::new(x, y), Size::new(w, h));
            renderer.start_layer(clip);
            renderer.fill_quad(
                renderer::Quad {
                    bounds: lens,
                    border: iced::Border {
                        width: 1.5,
                        radius: 10.into(),
                        color: palette.accent,
                    },
                    ..Default::default()
                },
                palette.background,
            );
            for i in 0..n {
                let Some(row) = snapshot.rows.get((line.0 - first) as usize) else {
                    break;
                };
                let cell = &row[start + i];
                if cell
                    .flags
                    .intersects(Flags::HIDDEN | Flags::WIDE_CHAR_SPACER)
                {
                    continue;
                }
                let mut glyph = cell.c.to_string();
                if let Some(chars) = cell.zerowidth() {
                    glyph.extend(chars)
                }
                renderer.fill_text(
                    Text {
                        font: glyph_font(cell.c, m.format.font),
                        size: Pixels(m.format.size.0 * 2.),
                        bounds: lens.size(),
                        line_height: text::LineHeight::Absolute(Pixels(m.height * 2.)),
                        ..m.format.with_content(glyph)
                    },
                    Point::new(x + 9. + i as f32 * width, y + 6.),
                    color(cell.fg, &colors, &palette),
                    lens,
                );
            }
            renderer.end_layer();
        }
    }
}

impl Grid<'_> {
    fn mouse(
        &self,
        state: &mut State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        event: mouse::Event,
        shell: &mut Shell<'_, Message>,
    ) {
        use mouse::{Button, Event as E, ScrollDelta, click::Kind};
        let Some(pos) = cursor.position_in(bounds).or_else(|| {
            state
                .held
                .and_then(|_| cursor.position_from(bounds.position()))
        }) else {
            if matches!(event, E::ButtonReleased(_)) {
                state.held = None
            }
            return;
        };
        let Some(m) = &state.metrics else { return };
        let mut term = self.session.term.lock().unwrap();
        let x = (pos.x / m.width) as usize;
        let y = (pos.y / m.height + self.residual(state)) as usize;
        let col = x.min(term.columns() - 1);
        let row = y.min(term.screen_lines() - 1);
        let cell = CellPoint::new(
            Line(row as i32 - term.grid().display_offset() as i32),
            Column(col),
        );
        let side = if pos.x / m.width - col as f32 >= 0.5 {
            Side::Right
        } else {
            Side::Left
        };
        let mods = state.modifiers;
        let mode = *term.mode();
        let reporting = mode.intersects(TermMode::MOUSE_MODE) && !mods.shift();
        let report = |button: u8, released: bool| {
            let code = button + u8::from(mods.alt()) * 8 + u8::from(mods.control()) * 16;
            if mode.contains(TermMode::SGR_MOUSE) {
                let suffix = if released { 'm' } else { 'M' };
                self.session
                    .write(format!("\x1b[<{code};{};{}{suffix}", col + 1, row + 1).into_bytes());
            } else if row < 223 && col < 223 {
                self.session.write(vec![
                    27,
                    91,
                    77,
                    32 + if released { 3 } else { code },
                    33 + col as u8,
                    33 + row as u8,
                ]);
            }
        };
        match event {
            E::ButtonPressed(button) => {
                shell.publish(Message::Focus(self.id));
                let code = match button {
                    Button::Left => 0,
                    Button::Middle => 1,
                    Button::Right => 2,
                    _ => return,
                };
                state.held = Some(code);
                if reporting {
                    report(code, false);
                } else if button == Button::Left {
                    if mods.control()
                        && let Some(link) = term.grid()[cell].hyperlink()
                    {
                        let url = link.uri();
                        if url.starts_with("https://") || url.starts_with("http://") {
                            open::that_in_background(url);
                            state.held = None;
                            return;
                        }
                    }
                    if mods.control() {
                        let row = &term.grid()[cell.line];
                        let delimiter = |c: &Cell| {
                            c.c.is_whitespace() && !c.flags.contains(Flags::WIDE_CHAR_SPACER)
                                || c.flags.contains(Flags::HIDDEN)
                                || matches!(
                                    c.c,
                                    '"' | '\'' | '`' | '<' | '>' | '(' | ')' | '[' | ']'
                                )
                        };
                        let begin = row[..Column(col)]
                            .iter()
                            .rposition(delimiter)
                            .map_or(0, |p| p + 1);
                        let token: String = row[Column(begin)..]
                            .iter()
                            .take_while(|c| !delimiter(c))
                            .filter(|c| !c.flags.contains(Flags::WIDE_CHAR_SPACER))
                            .flat_map(|c| {
                                std::iter::once(c.c)
                                    .chain(c.zerowidth().unwrap_or_default().iter().copied())
                            })
                            .collect();
                        drop(term);
                        let cwd = self.session.cwd();
                        state.held = None;
                        std::thread::spawn(move || open_path(&token, cwd));
                        return;
                    }
                    let click = mouse::Click::new(pos, button, state.click);
                    state.click = Some(click);
                    let kind = match click.kind() {
                        Kind::Double => SelectionType::Semantic,
                        Kind::Triple => SelectionType::Lines,
                        _ if mods.alt() => SelectionType::Block,
                        _ => SelectionType::Simple,
                    };
                    term.selection = Some(Selection::new(kind, cell, side));
                } else if button == Button::Right {
                    state.held = None;
                    shell.publish(Message::Panel(Some(crate::Panel::Context(
                        bounds.x + pos.x,
                        bounds.y + pos.y,
                    ))));
                } else if button == Button::Middle {
                    shell.publish(Message::Primary(self.id))
                }
            }
            E::ButtonReleased(_) => {
                let Some(code) = state.held.take() else {
                    return;
                };
                if reporting {
                    report(code, true)
                } else if code == 0
                    && let Some(s) = term.selection_to_string()
                    && !s.is_empty()
                {
                    shell.publish(Message::Copy(s));
                }
            }
            E::CursorMoved { .. } => {
                if reporting {
                    if mode.contains(TermMode::MOUSE_MOTION)
                        || (mode.contains(TermMode::MOUSE_DRAG) && state.held.is_some())
                    {
                        report(32 + state.held.unwrap_or(3), false)
                    }
                } else if state.held == Some(0)
                    && let Some(selection) = &mut term.selection
                {
                    selection.update(cell, side);
                } else {
                    return;
                }
            }
            E::WheelScrolled { delta } => {
                state.scroll += match delta {
                    ScrollDelta::Lines { y, .. } => 3. * y,
                    ScrollDelta::Pixels { y, .. } => y / m.height,
                };
                let lines = (state.scroll as i32).clamp(-100, 100);
                state.scroll = state.scroll.fract();
                if reporting {
                    for _ in 0..lines.abs() {
                        report(if lines > 0 { 64 } else { 65 }, false)
                    }
                } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL)
                    && !mods.shift()
                {
                    let arrow = if lines > 0 { b"\x1bOA" } else { b"\x1bOB" };
                    self.session
                        .write(arrow.repeat(lines.unsigned_abs() as usize));
                } else {
                    let before = term.grid().display_offset() as i32;
                    term.scroll_display(Scroll::Delta(lines));
                    let moved = term.grid().display_offset() as i32 - before;
                    if moved != 0 {
                        let residual = (self.residual(state) + moved as f32).clamp(-6., 6.);
                        state.easing = Some((residual, Instant::now()));
                    }
                }
            }
            _ => return,
        }
        shell.request_redraw();
        shell.capture_event();
    }
}

// Keep path resolution and editor startup off the renderer. Terminal output is
// never evaluated by a shell or passed as an option to a desktop file opener.
fn open_path(token: &str, cwd: Option<String>) {
    use std::{
        path::{Path, PathBuf},
        process::{Command, Stdio},
    };
    let token = token.trim_end_matches([',', ':', ';']);
    if token.is_empty() || token.contains(char::is_control) {
        return;
    }
    if token.starts_with("https://") || token.starts_with("http://") {
        let _ = open::that(token);
        return;
    }
    let mut parts = token.split(':');
    let name = parts.next().unwrap_or_default();
    let line = parts.next().and_then(|n| n.parse::<u32>().ok());
    let column = parts
        .next()
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(1);
    let path = if let Some(relative) = name.strip_prefix("~/") {
        let Some(home) = std::env::var_os("HOME") else {
            return;
        };
        PathBuf::from(home).join(relative)
    } else if Path::new(name).is_absolute() {
        PathBuf::from(name)
    } else {
        let Some(dir) = cwd else { return };
        PathBuf::from(dir).join(name)
    };
    let Ok(path) = path.canonicalize() else {
        return;
    };
    if !path.is_file() {
        return;
    }
    let preferred = ["VISUAL", "EDITOR"]
        .into_iter()
        .filter_map(|key| std::env::var(key).ok());
    for editor in preferred
        .chain(["code", "kate", "gedit", "gnome-text-editor", "mousepad"].map(String::from))
    {
        let mut words = editor.split_whitespace();
        let Some(binary) = words.next() else { continue };
        let name = Path::new(binary)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let mut command = Command::new(binary);
        command.args(words).stdin(Stdio::null());
        match (name, line) {
            ("vi" | "vim" | "nano" | "nvim" | "hx" | "micro", _) => continue,
            ("code" | "code-insiders" | "codium" | "cursor", Some(n)) => {
                command
                    .arg("--goto")
                    .arg(format!("{}:{n}:{column}", path.display()));
            }
            ("kate", Some(n)) => {
                command
                    .arg("--line")
                    .arg(n.to_string())
                    .arg("--column")
                    .arg(column.to_string())
                    .arg(&path);
            }
            ("gedit" | "gvim" | "emacs", Some(n)) => {
                command.arg(format!("+{n}")).arg(&path);
            }
            _ => {
                command.arg(&path);
            }
        }
        if command.status().is_ok_and(|status| status.success()) {
            return;
        }
    }
    eprintln!("Glass: set VISUAL to a graphical text editor to open file paths");
}
