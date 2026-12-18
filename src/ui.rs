use super::*;
use Message::*;
use iced::{
    Border, Center, Element, Fill, Font,
    widget::{column, row, stack, *},
};

fn surface(bg: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(bg.into()),
        border: Border {
            radius: radius.into(),
            width: 1.,
            color: Color::WHITE.scale_alpha(0.18),
        },
        ..Default::default()
    }
}
fn chip<'a>(
    label: impl Into<String>,
    msg: Message,
    on: bool,
    accent: Color,
) -> button::Button<'a, Message> {
    button(text(label.into()).size(14))
        .padding([7, 11])
        .style(move |_, status| {
            let alpha = if status == button::Status::Hovered {
                0.24
            } else if on {
                0.16
            } else {
                0.
            };
            button::Style {
                background: Some(accent.scale_alpha(alpha).into()),
                text_color: if on {
                    accent
                } else {
                    Color::from_rgb8(220, 224, 235)
                },
                border: iced::border::rounded(9),
                ..Default::default()
            }
        })
        .on_press(msg)
}
fn light(color: Color, msg: Message) -> Element<'static, Message> {
    button(space().width(12).height(12))
        .padding(0)
        .style(move |_, status| button::Style {
            background: Some(
                color
                    .scale_alpha(if status == button::Status::Hovered {
                        0.75
                    } else {
                        1.
                    })
                    .into(),
            ),
            border: iced::border::rounded(6),
            ..Default::default()
        })
        .on_press(msg)
        .into()
}
fn edit(cfg: &Config, change: impl FnOnce(&mut Config)) -> Message {
    let mut c = cfg.clone();
    change(&mut c);
    Change(Box::new(c))
}
impl App {
    pub fn view(&self) -> Element<'_, Message> {
        let cfg = &self.cfg;
        let tab = &self.tabs[self.index];
        let pal = cfg.palette_for(self.active().theme.as_deref().unwrap_or(&cfg.theme.name));
        let accent = pal.accent;
        let mut header = row![].spacing(8).align_y(Center);
        if cfg.window.decorations == "custom" {
            header = header
                .push(light(Color::from_rgb8(255, 96, 91), Quit))
                .push(light(Color::from_rgb8(255, 190, 52), Minimize))
                .push(light(Color::from_rgb8(41, 201, 71), Maximize))
                .push(space().width(8))
        }
        let mut tabs = row![].spacing(3).align_y(Center);
        for (i, t) in self.tabs.iter().enumerate() {
            let title = self.shells[&t.focus]
                .title
                .chars()
                .filter(|c| !c.is_control())
                .take(22)
                .collect::<String>();
            tabs = tabs.push(chip(title, Tab(i), i == self.index, accent));
            if i == self.index {
                tabs = tabs.push(chip("×", Close(t.focus), false, accent))
            }
        }
        header = header
            .push(scrollable(tabs).horizontal().height(38).width(iced::Shrink))
            .push(chip("+", Action("new_tab".into()), false, accent))
            .push(
                mouse_area(space().width(Fill).height(35))
                    .on_press(Drag)
                    .on_double_click(Maximize),
            )
            .push(chip("⚙", Action("settings".into()), false, accent));
        let panes = PaneGrid::new(&tab.panes, |_, id, _| {
            let s = &self.shells[id];
            let selected = tab.focus == *id;
            let grid = crate::grid::view(
                *id,
                &s.session,
                cfg,
                selected && self.focused && self.panel.is_none(),
                s.theme.as_deref(),
            );
            pane_grid::Content::new(container(grid).padding(3).style(move |_| {
                if tab.panes.len() > 1 {
                    surface(
                        if selected {
                            accent.scale_alpha(0.04)
                        } else {
                            Color::BLACK.scale_alpha(0.15)
                        },
                        5.,
                    )
                } else {
                    container::Style::default()
                }
            }))
        })
        .spacing(6)
        .on_resize(6, Split)
        .on_click(|p| Focus(*tab.panes.get(p).unwrap()));
        let pad = cfg.window.padding;
        let mut body = column![container(header).padding([9, 18])];
        if self.panel == Some(super::Panel::Search) {
            body = body.push(
                container(
                    row![
                        text_input("Search scrollback (regex)", &self.query)
                            .id("query")
                            .on_input(Query)
                            .on_submit(Submit),
                        chip("Find previous", Submit, true, accent),
                        chip("×", Panel(None), false, accent)
                    ]
                    .spacing(8),
                )
                .padding([0, 18]),
            )
        }
        body = body.push(
            container(panes)
                .padding(iced::Padding {
                    top: pad * 0.4,
                    left: pad,
                    right: pad,
                    bottom: (pad - 12.).max(0.),
                })
                .height(Fill),
        );
        body = body.push(row![
            space().width(Fill),
            mouse_area(space().width(18).height(13))
                .interaction(iced::mouse::Interaction::ResizingDiagonallyDown)
                .on_press(Grip)
        ]);
        let mut layers = stack![body];
        let t = self.progress;
        let offset = if t >= 1. || cfg.motion.reduce {
            0.
        } else {
            (-6. * t).exp() * (8. * t).cos()
        };
        if matches!(
            self.panel,
            Some(super::Panel::Settings | super::Panel::Palette)
        ) {
            layers = layers.push(
                mouse_area(opaque(
                    container(space())
                        .width(Fill)
                        .height(Fill)
                        .style(|_| container::background(Color::BLACK.scale_alpha(0.22))),
                ))
                .on_press(Panel(None)),
            );
            let sheet = move |_: &iced::Theme| surface(Color::from_rgba8(26, 29, 42, 0.97), 14.);
            if self.panel == Some(super::Panel::Settings) {
                let panel = container(self.settings())
                    .width(525)
                    .height(Fill)
                    .padding(18)
                    .style(sheet);
                layers = layers.push(
                    container(opaque(panel))
                        .align_right(Fill)
                        .padding(8. + offset.max(0.) * 14.),
                );
            } else {
                let mut list = column![].spacing(2);
                for name in self.commands() {
                    list = list.push(
                        row![
                            chip(name.replace('_', " "), Action(name.clone()), false, accent)
                                .width(Fill),
                            text(&cfg.keybindings[name]).size(13).color(accent)
                        ]
                        .align_y(Center),
                    )
                }
                let content = column![
                    text_input("Type a command…", &self.query)
                        .id("query")
                        .on_input(Query)
                        .on_submit(Submit),
                    scrollable(list.padding(iced::Padding::default().right(15))).height(235)
                ]
                .spacing(10);
                layers = layers.push(
                    container(opaque(
                        container(content).width(440).padding(15).style(sheet),
                    ))
                    .center_x(Fill)
                    .padding(iced::Padding::default().top(58. - offset * 32.)),
                );
            }
        }
        if let Some(e) = &self.error {
            layers = layers.push(
                container(
                    button(
                        text(format!("{}   ×", e.chars().take(320).collect::<String>())).size(13),
                    )
                    .style(button::danger)
                    .on_press(Dismiss),
                )
                .center_x(Fill)
                .align_bottom(Fill)
                .padding(14),
            )
        }
        container(layers)
            .width(Fill)
            .height(Fill)
            .style(move |_| {
                surface(
                    pal.background.scale_alpha(cfg.window.opacity),
                    cfg.window.radius,
                )
            })
            .into()
    }
    fn settings(&self) -> Element<'_, Message> {
        let c = &self.cfg;
        let a = c.palette().accent;
        let mut nav = column![].spacing(5);
        for (i, label) in ["Appearance", "Motion", "Shells", "Themes", "Keys"]
            .iter()
            .enumerate()
        {
            nav = nav.push(chip(*label, Page(i), i == self.page, a).width(114))
        }
        let mut fields = column![].spacing(13);
        macro_rules! range {
            ($name:expr, $section:ident.$key:ident, $range:expr, $step:expr) => {{
                let value = c.$section.$key;
                let label = row![
                    text($name).size(14),
                    space().width(Fill),
                    text(format!("{value:.2}")).size(13).color(a)
                ];
                let control = slider($range, value, move |v| {
                    edit(c, |cfg| cfg.$section.$key = (v * 100.0_f32).round() / 100.)
                })
                .step($step as f32);
                fields = fields.push(column![label, control].spacing(5));
            }};
        }
        macro_rules! toggle {
            ($label:expr, $($field:ident).+) => {{
                let control = checkbox(c.$($field).+)
                    .label($label)
                    .size(16)
                    .text_size(14)
                    .on_toggle(move |v| edit(c, |cfg| cfg.$($field).+ = v));
                fields = fields.push(control);
            }};
        }
        match self.page {
            0 => {
                range!("Opacity", window.opacity, 0.05..=1., 0.01);
                fields = fields.push(
                    checkbox(c.window.blur > 0.)
                        .label("Compositor blur · restart required")
                        .size(16)
                        .text_size(14)
                        .on_toggle(move |v| {
                            edit(c, |cfg| cfg.window.blur = if v { 28. } else { 0. })
                        }),
                );
                range!("Corner radius", window.radius, 0.0..=28., 1.);
                range!("Padding", window.padding, 6.0..=40., 1.);
                range!("Font size", font.size, 11.0..=18., 0.5);
                toggle!("Ligatures", font.ligatures);
                toggle!("Copy on select", copy_on_select);
                toggle!("Allow OSC 52 clipboard writes", osc52);
                let mut styles = row![].spacing(3);
                for name in ["block", "bar", "underline"] {
                    styles = styles.push(chip(
                        name,
                        edit(c, |cfg| cfg.cursor.style = name.into()),
                        c.cursor.style == name,
                        a,
                    ))
                }
                fields = fields.push(text("Cursor").size(14)).push(styles);
            }
            1 => {
                range!("Spring duration (seconds)", motion.spring, 0.1..=1., 0.05);
                toggle!("Reduce motion", motion.reduce);
                toggle!("Cursor glide", cursor.glide);
                toggle!("Smooth scrolling", motion.smooth_scroll);
            }
            2 => {
                for (i, p) in c.profiles.iter().enumerate() {
                    let default = p.name == c.shell.default;
                    fields = fields.push(column![
                        row![
                            chip(&p.name, Profile(i), true, a),
                            space().width(Fill),
                            chip(
                                if default { "Default" } else { "Set default" },
                                edit(c, |cfg| cfg.shell.default = p.name.clone()),
                                default,
                                a
                            )
                        ],
                        text(&p.command).size(12)
                    ])
                }
            }
            3 => {
                for name in c.themes().cloned() {
                    let p = c.palette_for(&name);
                    fields = fields.push(
                        button(
                            row![
                                text("●").color(p.accent),
                                text(name.clone()).color(p.foreground),
                                space().width(Fill),
                                text(if name == c.theme.name { "✓" } else { "" }).color(p.accent)
                            ]
                            .spacing(9),
                        )
                        .width(Fill)
                        .padding(12)
                        .style(move |_, _| button::Style {
                            background: Some(p.background.into()),
                            border: iced::border::rounded(9),
                            ..Default::default()
                        })
                        .on_press(edit(c, |cfg| cfg.theme.name = name)),
                    );
                }
                fields = fields
                    .push(text_input("/path/to/theme.toml", &self.query).on_input(Query))
                    .push(row![
                        chip("Import", ThemeFile(true), true, a),
                        chip("Export", ThemeFile(false), false, a)
                    ]);
            }
            _ => {
                for (name, key) in &c.keybindings {
                    fields = fields.push(
                        row![
                            text(name.replace('_', " ")).size(14),
                            space().width(Fill),
                            chip(
                                if self.bind.as_ref() == Some(name) {
                                    "Press keys…"
                                } else {
                                    key
                                },
                                Bind(name.clone()),
                                true,
                                a
                            )
                        ]
                        .align_y(Center),
                    )
                }
            }
        }
        column![
            row![
                text("Settings").size(21),
                space().width(Fill),
                chip("Esc   ×", Panel(None), false, a)
            ]
            .align_y(Center),
            row![nav, scrollable(fields.padding([0, 10])).width(Fill)]
                .spacing(10)
                .height(Fill),
            text("config.toml").size(13).color(a),
            scrollable(text(c.preview()).font(Font::MONOSPACE).size(12)).height(93)
        ]
        .spacing(12)
        .into()
    }
}
