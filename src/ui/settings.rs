use super::*;
use iced::{
    Font, font,
    widget::{column, row, stack},
};

const PAGES: [(&str, &str); 7] = [
    ("window", "Appearance"),
    ("type", "Text & cursor"),
    ("theme", "Themes"),
    ("motion", "Motion"),
    ("terminal", "Shells"),
    ("keys", "Shortcuts"),
    ("settings", "Behavior"),
];

fn heading(title: &'static str) -> Text<'static> {
    text(title)
        .font(Font {
            weight: font::Weight::Semibold,
            ..Font::DEFAULT
        })
        .size(20)
        .color(TEXT)
}

fn group<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(16)
        .width(Fill)
        .style(|_| {
            container::background(CARD).border(iced::border::rounded(14).width(1).color(LINE))
        })
        .into()
}

fn switch<'a>(
    title: &'static str,
    value: bool,
    change: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    row![
        text(title).size(15).width(Fill),
        toggler(value)
            .size(20)
            .on_toggle(change)
            .style(|theme, status| {
                let mut style = toggler::default(theme, status);
                style.foreground = TEXT.into();
                style
            })
    ]
    .align_y(Center)
    .spacing(8)
    .into()
}

fn range<'a>(
    title: &'static str,
    value: f32,
    limits: std::ops::RangeInclusive<f32>,
    step: f32,
    display: String,
    set: fn(&mut Config, f32),
) -> Element<'a, Message> {
    column![
        row![
            text(title).size(15),
            space().width(Fill),
            text(display).size(14).color(BLUE)
        ]
        .align_y(Center),
        slider(limits, value, move |v| Preview(
            set,
            (v * 100.).round() / 100.
        ))
        .step(step)
        .on_release(CommitPreview)
        .height(22)
        .style(|theme, status| {
            let mut style = slider::default(theme, status);
            style.rail.backgrounds = (BLUE.into(), color!(0x404653).into());
            style.handle.background = if status == slider::Status::Active {
                BLUE
            } else {
                TEXT
            }
            .into();
            style.with_circular_handle(6)
        })
    ]
    .spacing(5)
    .into()
}

fn scroller() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(5).scroller_width(5))
}

impl App {
    pub(super) fn settings(&self) -> Element<'_, Message> {
        let size = self.settings_size();
        let compact = size.width < 630.;
        let pad = if compact { 10. } else { 18. };
        let rail = if compact {
            60.
        } else {
            (size.width * 0.235).clamp(172., 218.)
        };
        // Keep every destination reachable without scrolling even at minimum height.
        let short = size.height < 380.;
        let mut nav = column![].spacing(if short { 2 } else { 5 });
        for (i, (symbol, title)) in PAGES.iter().enumerate() {
            let selected = self.page == i;
            let mut item = row![icon(symbol, if selected { BLUE } else { MUTED })]
                .align_y(Center)
                .spacing(10);
            if !compact {
                item = item.push(text(*title).size(15))
            }
            let b = button(item)
                .on_press(Page(i))
                .width(Fill)
                .padding([if short { 5 } else { 10 }, 11])
                .style(move |_, status| {
                    let bg = if selected {
                        color!(0x304b70)
                    } else if status == button::Status::Hovered {
                        LINE
                    } else {
                        Color::TRANSPARENT
                    };
                    button::Style {
                        background: Some(bg.into()),
                        text_color: if selected { TEXT } else { MUTED },
                        border: iced::border::rounded(10),
                        ..Default::default()
                    }
                });
            nav = if compact {
                nav.push(
                    tooltip(b, text(*title).size(13), tooltip::Position::Right)
                        .delay(std::time::Duration::from_millis(450))
                        .style(container::dark),
                )
            } else {
                nav.push(b)
            };
        }
        let mut brand = row![svg(svg::Handle::from_memory(LOGO)).height(28).width(28)]
            .align_y(Center)
            .spacing(9);
        if !compact {
            brand = brand.push(heading("Settings"));
        }
        let mut sidebar_content = column![].spacing(14);
        if !short {
            sidebar_content =
                sidebar_content.push(container(brand).height(35).align_y(Center).padding([0, 5]));
        }
        let sidebar =
            container(sidebar_content.push(scrollable(nav).direction(scroller()).height(Fill)))
                .width(rail)
                .height(Fill)
                .padding([15, 10])
                .style(|_| {
                    container::background(RAIL)
                        .border(iced::border::rounded(iced::border::left(16)))
                });
        let toolbar = row![
            heading(PAGES[self.page].1),
            space().width(Fill),
            tool(
                if self.panel_ratio.is_some() {
                    "restore"
                } else {
                    "full"
                },
                if self.panel_ratio.is_some() {
                    "Fit to window"
                } else {
                    "Expand settings"
                },
                FitSettings,
                MUTED,
                false
            ),
            tool("close", "Close settings", Panel(None), TEXT, false)
        ]
        .height(35)
        .align_y(Center)
        .spacing(4);
        let fields = self.settings_fields(size.width - rail - pad * 2.);
        let body = container(
            column![
                toolbar,
                scrollable(fields.padding(iced::Padding::default().right(9)))
                    .id("settings-body")
                    .width(Fill)
                    .height(Fill)
                    .direction(scroller())
            ]
            .spacing(14),
        )
        .padding(iced::Padding {
            top: 15.,
            left: pad,
            right: pad - 6.,
            bottom: 22.,
        })
        .width(Fill)
        .height(Fill);
        let grip = mouse_area(container(icon("resize", MUTED)).center(24))
            .interaction(Interaction::ResizingDiagonallyDown)
            .on_press(ResizeSettings(true));
        let content = stack![
            row![sidebar, body].height(Fill),
            container(grip).align_right(Fill).align_bottom(Fill)
        ];
        container(content)
            .padding(1)
            .width(size.width)
            .height(size.height)
            .style(|_| surface(BASE, 17.))
            .into()
    }

    fn settings_fields(&self, width: f32) -> Column<'_, Message> {
        let c = &self.cfg;
        let mut fields = column![].spacing(12);
        macro_rules! toggle {
            ($title:expr,$($field:ident).+) => {
                switch($title,c.$($field).+,move |on|edit(c,|cfg|cfg.$($field).+ = on))
            }
        }
        match self.page {
            0 => {
                fields = fields.push(group(
                    column![
                        range(
                            "Opacity",
                            c.window.opacity,
                            0.05..=1.,
                            0.01,
                            format!("{:.0}%", 100. * c.window.opacity),
                            |cfg, v| cfg.window.opacity = v
                        ),
                        range(
                            "Padding",
                            c.window.padding,
                            6.0..=40.,
                            1.,
                            format!("{} px", c.window.padding),
                            |cfg, v| cfg.window.padding = v
                        ),
                        range(
                            "Corner radius",
                            c.window.radius,
                            0.0..=28.,
                            1.,
                            format!("{} px", c.window.radius),
                            |cfg, v| cfg.window.radius = v
                        )
                    ]
                    .spacing(12),
                ));
                fields = fields.push(group(
                    column![
                        switch("Background blur", c.window.blur > 0., move |v| edit(
                            c,
                            |cfg| cfg.window.blur = if v { 28. } else { 0. }
                        )),
                        switch(
                            "System title bar",
                            c.window.decorations == "native",
                            move |v| edit(c, |cfg| cfg.window.decorations =
                                if v { "native" } else { "custom" }.into())
                        ),
                        text("Restart Glass to apply these two options.")
                            .size(13)
                            .color(MUTED)
                    ]
                    .spacing(14),
                ));
            }
            1 => {
                let names = fonts::names();
                let selected = names
                    .iter()
                    .copied()
                    .find(|n| n.eq_ignore_ascii_case(&c.font.family));
                let sample = container(
                    text("Aa  0O  1Il  {}  =>")
                        .size(c.font.size.min(28.))
                        .color(c.palette().foreground)
                        .font(fonts::font_for(&c.font.family)),
                )
                .padding(11)
                .width(Fill)
                .style(move |_| surface(c.palette().background, 9.));
                fields = fields.push(group(
                    column![
                        row![
                            pick_list(names, selected, move |v| edit(c, |cfg| cfg.font.family =
                                v.into()))
                            .placeholder("Monospace")
                            .text_size(14)
                            .width(Fill),
                            chip("Import", Choose(FileAction::ImportFont), true, BLUE)
                        ]
                        .spacing(8)
                        .align_y(Center),
                        sample,
                        range(
                            "Font size",
                            c.font.size,
                            8.0..=40.,
                            0.5,
                            format!("{} px", c.font.size),
                            |cfg, v| cfg.font.size = v
                        ),
                        range(
                            "Line height",
                            c.font.line_height,
                            1.0..=2.,
                            0.05,
                            format!("{}×", c.font.line_height),
                            |cfg, v| cfg.font.line_height = v
                        ),
                        toggle!("Ligatures", font.ligatures)
                    ]
                    .spacing(13),
                ));
                let mut cursor = column![].spacing(10);
                for (title, names, selected) in [
                    (
                        "Cursor",
                        [("block", "Block"), ("bar", "Bar"), ("underline", "Line")],
                        &c.cursor.style,
                    ),
                    (
                        "Blink",
                        [("fade", "Fade"), ("hard", "Blink"), ("off", "Off")],
                        &c.cursor.blink,
                    ),
                ] {
                    let mut choices = row![].spacing(4);
                    for (name, caption) in names {
                        choices = choices.push(chip(
                            caption,
                            edit(c, |cfg| {
                                if title == "Cursor" {
                                    cfg.cursor.style = name.into()
                                } else {
                                    cfg.cursor.blink = name.into()
                                }
                            }),
                            selected == name,
                            BLUE,
                        ));
                    }
                    if width < 350. {
                        cursor = cursor.push(text(title).size(15)).push(choices);
                    } else {
                        cursor = cursor.push(
                            row![text(title).size(15), space().width(Fill), choices]
                                .align_y(Center),
                        );
                    }
                }
                fields = fields.push(group(cursor));
            }
            3 => {
                let mut motion = column![toggle!("Reduce motion", motion.reduce)].spacing(16);
                if !c.motion.reduce {
                    motion = motion
                        .push(toggle!("Cursor glide", cursor.glide))
                        .push(toggle!("Smooth scrolling", motion.smooth_scroll))
                        .push(range(
                            "Duration",
                            c.motion.spring,
                            0.1..=1.,
                            0.05,
                            format!("{:.0} ms", c.motion.spring * 1000.),
                            |cfg, v| cfg.motion.spring = v,
                        ));
                }
                fields = fields.push(group(motion));
            }
            4 => {
                for (i, p) in c.profiles.iter().enumerate() {
                    let default = p.name == c.shell.default;
                    fields = fields.push(group(
                        row![
                            column![
                                text(&p.name).size(15),
                                text(&p.command).size(12).color(MUTED)
                            ]
                            .spacing(3)
                            .width(Fill),
                            chip(
                                if default { "Default" } else { "Set default" },
                                edit(c, |cfg| cfg.shell.default = p.name.clone()),
                                default,
                                BLUE
                            ),
                            tool("plus", "Open in new tab", Profile(i), TEXT, false)
                        ]
                        .align_y(Center)
                        .spacing(4),
                    ));
                }
            }
            2 => {
                fields = fields.push(
                    row![
                        chip("Import theme", Choose(FileAction::ImportTheme), true, BLUE),
                        chip("Export", Choose(FileAction::ExportTheme), false, BLUE)
                    ]
                    .spacing(8),
                );
                let mut cards = iced::widget::Grid::new()
                    .columns(((width / 184.) as usize).max(1))
                    .spacing(9)
                    .height(iced::Shrink);
                for name in c.themes() {
                    let p = c.palette_for(name);
                    let active = *name == c.theme.name;
                    let mut colors = row![].spacing(5);
                    for color in p.ansi[1..7].iter().copied() {
                        colors = colors.push(container(space().height(7).width(Fill)).style(
                            move |_| container::background(color).border(iced::border::rounded(5)),
                        ));
                    }
                    let card = column![
                        row![
                            text(label(name)).size(15).color(p.foreground),
                            space().width(Fill),
                            icon("check", p.accent).opacity(if active { 1.0_f32 } else { 0.0_f32 })
                        ],
                        colors
                    ]
                    .spacing(14);
                    cards = cards.push(
                        button(card)
                            .padding(14)
                            .width(Fill)
                            .height(78.)
                            .style(move |_, status| button::Style {
                                background: Some(p.background.into()),
                                border: Border {
                                    width: 1.5,
                                    color: if active || status == button::Status::Hovered {
                                        p.accent
                                    } else {
                                        Color::WHITE.scale_alpha(0.1)
                                    },
                                    radius: 12.into(),
                                },
                                ..Default::default()
                            })
                            .on_press(Theme(name.clone())),
                    );
                }
                fields = fields.push(cards);
            }
            6 => {
                fields = fields.push(group(
                    column![
                        toggle!("Copy on select", copy_on_select),
                        toggle!("Allow OSC 52 clipboard writes", osc52)
                    ]
                    .spacing(15),
                ));
                let mut choices = vec![0, 1000, 5000, 10000, 25000, 50000, 100000];
                if !choices.contains(&c.scrollback.lines) {
                    choices.push(c.scrollback.lines);
                    choices.sort_unstable();
                }
                fields = fields.push(group(
                    row![
                        text("Scrollback lines").size(15).width(Fill),
                        pick_list(choices, Some(c.scrollback.lines), move |n| edit(c, |cfg| {
                            cfg.scrollback.lines = n
                        }))
                        .text_size(14)
                    ]
                    .align_y(Center),
                ));
            }
            _ => {
                fields = fields.push(
                    text("Select a shortcut and press the new keys.")
                        .size(13)
                        .color(MUTED),
                );
                let mut keys = column![].spacing(5);
                for (name, key) in &c.keybindings {
                    keys = keys.push(
                        row![
                            text(label(name)).size(14).width(Fill),
                            chip(
                                if self.bind.as_ref() == Some(name) {
                                    "Press keys…"
                                } else {
                                    key
                                },
                                Bind(name.clone()),
                                true,
                                BLUE
                            )
                        ]
                        .spacing(6)
                        .align_y(Center),
                    )
                }
                fields = fields.push(group(keys));
            }
        }
        fields
    }
}
