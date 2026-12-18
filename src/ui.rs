use super::*;
use controls::{LOGO, icon, tool};
use iced::{color, mouse::Interaction, window::Direction as Edge};
const MUTED: Color = color!(0xb5bfd3);
const PANEL: Color = color!(0x1b1f2c);
const CARD: Color = color!(0x252a38);

use Message::*;
use iced::{
    Border, Center, Element, Fill,
    widget::{column, row, stack, *},
};

fn surface(bg: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(bg.into()),
        border: Border {
            radius: radius.into(),
            width: 1.,
            color: Color::WHITE.scale_alpha(0.12),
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
fn resize_frame<'a>() -> Element<'a, Message> {
    use Edge::*;
    let handle = |dir, w, h| {
        let cursor = match dir {
            East | West => Interaction::ResizingHorizontally,
            North | South => Interaction::ResizingVertically,
            NorthWest | SouthEast => Interaction::ResizingDiagonallyDown,
            _ => Interaction::ResizingDiagonallyUp,
        };
        mouse_area(space().width(w).height(h))
            .interaction(cursor)
            .on_press(Grip(dir))
    };
    let edge = iced::Length::Fixed(7.);
    let corner = iced::Length::Fixed(18.);
    column![
        row![
            handle(NorthWest, corner, edge),
            handle(North, Fill, edge),
            handle(NorthEast, corner, edge)
        ],
        row![
            handle(West, edge, Fill),
            space().width(Fill),
            handle(East, edge, Fill)
        ]
        .height(Fill),
        row![
            handle(SouthWest, corner, edge),
            handle(South, Fill, edge),
            handle(SouthEast, corner, edge)
        ]
    ]
    .into()
}

fn label(name: &str) -> String {
    let mut value = name.replace('_', " ");
    if let Some(first) = value.get_mut(..1) {
        first.make_ascii_uppercase()
    }
    value
}
fn tint(a: Color, on: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if status == button::Status::Hovered {
            a.scale_alpha(0.21)
        } else if on {
            a.scale_alpha(0.14)
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(bg.into()),
            text_color: if on { a } else { color!(0xe5e9f3) },
            border: iced::border::rounded(9),
            ..Default::default()
        }
    }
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
        let mut tabs = row![].spacing(4).align_y(Center);
        let room = (self.size.width - if self.lens { 318. } else { 282. }).max(65.);
        let count = ((room / 132.).floor().max(1.) as usize).min(self.tabs.len());
        let first = (self.index + 1).saturating_sub(count);
        for (i, t) in self.tabs.iter().enumerate().skip(first).take(count) {
            let active = i == self.index;
            let close_width = if self.size.width > 490. { 32. } else { 0. };
            let max_chars =
                (((room - close_width) / count as f32 - 47.) / 8.5).clamp(3., 32.) as usize;
            let shell = &self.shells[&t.focus];
            let mut title = shell
                .title
                .chars()
                .filter(|c| !c.is_control())
                .take(max_chars + 1)
                .collect::<String>();
            if title.trim().is_empty()
                || (title.chars().count() > max_chars
                    && shell.name.chars().count() <= max_chars
                    && max_chars < 9)
            {
                title = shell.name.clone();
            }
            if title.chars().count() > max_chars {
                title = title.chars().take(max_chars - 1).chain(['…']).collect();
            }
            let mut tab = row![
                button(
                    row![
                        icon("terminal", if active { accent } else { MUTED }),
                        text(title).size(14)
                    ]
                    .align_y(Center)
                    .spacing(6)
                )
                .padding([7, 9])
                .style(tint(accent, active))
                .on_press(Tab(i))
            ]
            .align_y(Center);
            if active && self.size.width > 490. {
                tab = tab.push(tool("close", "Close pane", Close(t.focus), MUTED, false));
            }
            tabs = tabs.push(tab);
        }
        let mut header = row![
            container(tabs).max_width(room).clip(true),
            tool(
                "plus",
                "New tab",
                Action("new_tab".into()),
                pal.foreground,
                false
            ),
            mouse_area(space().width(Fill).height(34))
                .on_press(Drag)
                .on_double_click(Maximize),
            tool(
                "tabs",
                "Show open tabs",
                Action("show_open_tabs".into()),
                pal.foreground,
                false
            ),
            tool("menu", "Menu", Action("menu".into()), pal.foreground, false)
        ]
        .align_y(Center)
        .spacing(5);
        if self.lens {
            header = header.push(tool(
                "zoom",
                "Turn off magnifier (Esc)",
                Action("magnifier".into()),
                accent,
                true,
            ));
        }
        if self.custom_frame {
            header = header
                .push(space().width(7))
                .push(tool("min", "Minimize", Minimize, color!(0xffd081), true))
                .push(tool(
                    if self.fullscreen { "restore" } else { "full" },
                    if self.fullscreen {
                        "Leave full screen"
                    } else {
                        "Full screen"
                    },
                    Action("fullscreen".into()),
                    color!(0x81edd1),
                    true,
                ))
                .push(tool("close", "Close window", Quit, color!(0xff97aa), true));
        }
        let panes = PaneGrid::new(&tab.panes, |_, id, _| {
            let s = &self.shells[id];
            let selected = tab.focus == *id;
            let grid = crate::grid::view(
                *id,
                &s.session,
                cfg,
                selected && self.focused && self.panel.is_none(),
                s.theme.as_deref(),
                self.lens && self.panel.is_none(),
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
        let mut body = column![container(header).padding([11, 15])];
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
                    bottom: pad,
                })
                .height(Fill),
        );
        let mut layers = stack![body];

        let t = self.progress;
        let offset = if t >= 1. || cfg.motion.reduce {
            0.
        } else {
            (-6. * t).exp() * (8. * t).cos()
        };
        if matches!(
            self.panel,
            Some(
                super::Panel::Settings
                    | super::Panel::Palette
                    | super::Panel::Tabs
                    | super::Panel::About
                    | super::Panel::Menu
            )
        ) {
            layers = layers.push(opaque(
                mouse_area(
                    container(space())
                        .width(Fill)
                        .height(Fill)
                        .style(|_| container::background(Color::BLACK.scale_alpha(0.32))),
                )
                .on_press(Panel(None)),
            ));
            let sheet = |_: &iced::Theme| surface(PANEL, 18.);
            let lift = offset * 15.;
            if self.panel == Some(super::Panel::Menu) {
                let menu = container(scrollable(
                    self.menu()
                        .padding(iced::Padding::default().left(10.).right(15.)),
                ))
                .width(300)
                .max_height((self.size.height - 68.).max(100.))
                .padding([10, 4])
                .style(sheet);
                layers = layers.push(
                    container(opaque(menu))
                        .align_right(Fill)
                        .padding(iced::Padding::default().top(53. - lift).right(13.)),
                );
            } else if self.panel != Some(super::Panel::Palette) {
                let (content, w, h): (Element<'_, Message>, f32, f32) = match self.panel {
                    Some(super::Panel::Settings) => (self.settings(), 720., 504.),
                    Some(super::Panel::Tabs) => (self.overview(), 780., 510.),
                    _ => (self.about(), 350., 286.),
                };
                let panel = container(content)
                    .width(w.min(self.size.width - 24.))
                    .height(h.min(self.size.height - 24.))
                    .padding(if self.size.width < 580. { 12. } else { 22. })
                    .style(sheet);
                layers = layers.push(
                    container(opaque(panel))
                        .center(Fill)
                        .padding(iced::Padding::default().bottom(lift.max(0.))),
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
        if self.custom_frame && !self.fullscreen {
            layers = layers.push(resize_frame());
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
    fn menu(&self) -> Column<'_, Message> {
        let a = self.cfg.palette().accent;
        let mut list = column![
            row![
                button(
                    row![icon("zoom", a), text("Magnifier").size(14)]
                        .spacing(6)
                        .align_y(Center)
                )
                .padding([7, 4])
                .style(tint(a, self.lens))
                .on_press(Action("magnifier".into())),
                space().width(Fill),
                chip("−", Zoom(-1), false, a),
                chip(format!("{:.1}", self.cfg.font.size), Zoom(0), true, a),
                chip("+", Zoom(1), false, a)
            ]
            .spacing(5)
            .align_y(Center),
            rule::horizontal(1),
            text("Themes").color(MUTED).size(12)
        ]
        .spacing(5);
        let mut colors = row![].spacing(7);
        for name in ["aurora", "orchid", "mint", "ember", "rose", "graphite"] {
            let p = self.cfg.palette_for(name);
            let selected = name == self.cfg.theme.name;
            let b = button(
                container(icon("check", p.foreground).opacity(if selected {
                    1.0_f32
                } else {
                    0.0_f32
                }))
                .center(24),
            )
            .padding(4)
            .style(move |_, status| button::Style {
                background: Some(p.background.into()),
                border: Border {
                    width: if selected || status == button::Status::Hovered {
                        3.
                    } else {
                        1.5
                    },
                    color: p.accent,
                    radius: 10.into(),
                },
                ..Default::default()
            })
            .on_press(Theme(name.into()));
            colors = colors.push(
                tooltip(b, text(label(name)).size(13), tooltip::Position::Bottom)
                    .style(container::dark),
            );
        }
        list = list
            .push(colors)
            .push(space().height(4))
            .push(rule::horizontal(1));
        for (i, (glyph, name)) in [
            ("plus", "new_tab"),
            ("window", "new_window"),
            ("tabs", "show_open_tabs"),
            ("settings", "settings"),
            ("keys", "shortcuts"),
            ("about", "about"),
        ]
        .iter()
        .enumerate()
        {
            if i == 3 {
                list = list.push(rule::horizontal(1))
            }
            let key = self.cfg.keybindings.get(*name).cloned().unwrap_or_default();
            list = list.push(
                button(
                    row![
                        icon(glyph, MUTED),
                        text(label(name)).size(14),
                        space().width(Fill),
                        text(key).size(12).color(MUTED)
                    ]
                    .spacing(9)
                    .align_y(Center),
                )
                .on_press(Action(name.to_string()))
                .width(Fill)
                .style(tint(a, false))
                .padding([7, 6]),
            );
        }
        list
    }

    fn overview(&self) -> Element<'_, Message> {
        let a = self.cfg.palette().accent;
        let mut cards = iced::widget::Grid::new()
            .columns(if self.size.width < 620. { 1 } else { 2 })
            .spacing(12)
            .height(iced::Shrink);
        for (i, t) in self.tabs.iter().enumerate() {
            let s = &self.shells[&t.focus];
            let preview = PaneGrid::new(&t.panes, |_, id, _| {
                let shell = &self.shells[id];
                let bg = self
                    .cfg
                    .palette_for(shell.theme.as_deref().unwrap_or(&self.cfg.theme.name))
                    .background;
                pane_grid::Content::new(
                    container(crate::grid::preview(shell, &self.cfg))
                        .padding(6)
                        .style(move |_| container::background(bg)),
                )
            })
            .spacing(2)
            .on_click(move |_| Tab(i));
            let name = s
                .title
                .chars()
                .filter(|c| !c.is_control())
                .take(26)
                .collect::<String>();
            cards = cards.push(
                button(
                    column![
                        row![
                            icon("terminal", a),
                            text(name).size(14),
                            space().width(Fill),
                            text(format!("{:02}", i + 1)).color(MUTED).size(12)
                        ]
                        .align_y(Center)
                        .spacing(6),
                        preview
                    ]
                    .spacing(9),
                )
                .on_press(Tab(i))
                .width(Fill)
                .height(184.)
                .padding(11)
                .style(move |_, status| button::Style {
                    background: Some(CARD.into()),
                    text_color: Color::WHITE,
                    border: Border {
                        color: if i == self.index || status == button::Status::Hovered {
                            a
                        } else {
                            CARD
                        },
                        width: 1.5,
                        radius: 12.into(),
                    },
                    ..Default::default()
                }),
            );
        }
        column![
            row![
                text(format!("Open tabs  ·  {}", self.tabs.len())).size(21),
                space().width(Fill),
                tool("plus", "New tab", Action("new_tab".into()), a, true),
                tool("close", "Close", Panel(None), MUTED, false)
            ]
            .spacing(8)
            .align_y(Center),
            scrollable(container(cards).padding(iced::Padding::default().right(12))).height(Fill)
        ]
        .spacing(15)
        .into()
    }

    fn about(&self) -> Element<'_, Message> {
        let logo = svg(svg::Handle::from_memory(LOGO)).width(68).height(68);
        column![
            row![
                space().width(Fill),
                tool("close", "Close", Panel(None), MUTED, false)
            ],
            logo,
            text("Glass").size(26),
            text(format!(
                "Linux terminal   ·   v{}",
                env!("CARGO_PKG_VERSION")
            ))
            .size(14)
            .color(MUTED),
            chip(
                "Keyboard shortcuts",
                Action("shortcuts".into()),
                true,
                self.cfg.palette().accent
            )
        ]
        .align_x(Center)
        .spacing(7)
        .into()
    }
    fn settings(&self) -> Element<'_, Message> {
        let c = &self.cfg;
        let a = c.palette().accent;
        let compact = self.size.width < 600.;
        let pages = [
            ("window", "Appearance"),
            ("type", "Text & cursor"),
            ("theme", "Themes"),
            ("motion", "Motion"),
            ("terminal", "Shells"),
            ("keys", "Shortcuts"),
            ("settings", "Behavior"),
        ];
        let mut nav = column![].spacing(4);
        for (i, (symbol, title)) in pages.iter().enumerate() {
            let mut item = row![icon(symbol, if self.page == i { a } else { MUTED })]
                .spacing(10)
                .align_y(Center);
            if !compact {
                item = item.push(text(*title).size(14))
            }
            let b = button(item)
                .style(tint(a, self.page == i))
                .on_press(Page(i))
                .width(if compact { 40 } else { 152 })
                .padding([10, 11]);
            nav = if compact {
                nav.push(
                    tooltip(b, text(*title).size(12), tooltip::Position::Right)
                        .style(container::dark),
                )
            } else {
                nav.push(b)
            };
        }
        let mut fields = column![].spacing(15);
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
                fields = fields.push(
                    checkbox(c.window.decorations == "native")
                        .label("Native window frame · restart required")
                        .size(16)
                        .text_size(14)
                        .on_toggle(move |on| {
                            edit(c, |cfg| {
                                cfg.window.decorations = if on { "native" } else { "custom" }.into()
                            })
                        }),
                );
            }
            1 => {
                fields = fields.push(
                    text("Choose an installed font or drop a monospace font here.")
                        .size(13)
                        .color(MUTED),
                );
                let names = fonts::names();
                let selected = names
                    .iter()
                    .copied()
                    .find(|n| n.eq_ignore_ascii_case(&c.font.family));
                fields = fields.push(
                    row![
                        pick_list(names, selected, move |v| edit(c, |cfg| cfg.font.family =
                            v.into()))
                        .placeholder("System monospace")
                        .text_size(14)
                        .width(Fill),
                        chip("Import font", Choose(FileAction::ImportFont), true, a)
                    ]
                    .spacing(7)
                    .align_y(Center),
                );
                fields = fields.push(
                    container(
                        text("Glass  →  Aa  0O  1Il  {}  =>")
                            .size(c.font.size)
                            .font(fonts::font_for(&c.font.family)),
                    )
                    .padding(13)
                    .width(Fill)
                    .style(move |_| surface(c.palette().background, 10.)),
                );
                range!("Font size", font.size, 8.0..=40., 0.5);
                range!("Line height", font.line_height, 1.0..=2., 0.05);
                toggle!("Ligatures", font.ligatures);
                let mut styles = row![].spacing(3);
                for name in ["block", "bar", "underline"] {
                    styles = styles.push(chip(
                        name,
                        edit(c, |cfg| cfg.cursor.style = name.into()),
                        c.cursor.style == name,
                        a,
                    ))
                }
                fields = fields.push(text("Cursor shape").size(14)).push(styles);
                let mut blink = row![].spacing(5);
                for (name, title) in [("fade", "Fade"), ("hard", "Blink"), ("off", "Steady")] {
                    blink = blink.push(chip(
                        title,
                        edit(c, |cfg| cfg.cursor.blink = name.into()),
                        c.cursor.blink == name,
                        a,
                    ));
                }
                fields = fields.push(text("Cursor animation").size(14)).push(blink);
            }
            3 => {
                range!("Spring duration (seconds)", motion.spring, 0.1..=1., 0.05);
                toggle!("Reduce motion", motion.reduce);
                toggle!("Cursor glide", cursor.glide);
                toggle!("Smooth scrolling", motion.smooth_scroll);
            }
            4 => {
                fields = fields.push(
                    text("Choose a shell to open it in a new tab.")
                        .size(13)
                        .color(MUTED),
                );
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
            2 => {
                fields = fields.push(
                    row![
                        chip("Import theme", Choose(FileAction::ImportTheme), true, a),
                        chip("Export current", Choose(FileAction::ExportTheme), false, a)
                    ]
                    .spacing(5),
                );
                fields = fields.push(
                    text("Drop a Glass theme here to add it to your collection.")
                        .size(13)
                        .color(MUTED),
                );
                let mut cards = iced::widget::Grid::new()
                    .columns(if compact { 1 } else { 2 })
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
                toggle!("Copy on select", copy_on_select);
                toggle!("Allow OSC 52 clipboard writes", osc52);
                fields = fields
                    .push(text(format!("Scrollback  ·  {} lines", c.scrollback.lines)).size(14))
                    .push(
                        slider(0..=100000, c.scrollback.lines as i32, move |v| {
                            edit(c, |cfg| cfg.scrollback.lines = v as usize)
                        })
                        .step(500),
                    );
            }
            _ => {
                fields = fields.push(
                    text("Select a shortcut, then press its new keys.")
                        .size(13)
                        .color(MUTED),
                );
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
        let body = container(
            scrollable(fields.padding([4, 12]))
                .id("settings-body")
                .width(Fill)
                .height(Fill),
        )
        .width(Fill);
        column![
            row![
                text("Settings").size(22),
                text(" / ").color(MUTED).size(17),
                text(pages[self.page].1).size(16).color(a),
                space().width(Fill),
                tool("close", "Close", Panel(None), MUTED, false)
            ]
            .align_y(Center)
            .spacing(5),
            row![
                scrollable(nav)
                    .width(if compact { 49 } else { 161 })
                    .height(Fill),
                rule::vertical(1),
                body
            ]
            .spacing(if compact { 4 } else { 12 })
            .height(Fill)
        ]
        .spacing(18)
        .into()
    }
}
