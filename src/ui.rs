mod settings;
mod tools;
use super::*;
use controls::{LOGO, icon, tool};
use iced::{color, mouse::Interaction, window::Direction as Edge};
pub const BASE: Color = color!(0x181a1f);
pub const BLUE: Color = color!(0x76b6ff);
const RAIL: Color = color!(0x20242d);
const TEXT: Color = color!(0xf1f3f8);
const MUTED: Color = color!(0xafb8c8);
const LINE: Color = color!(0x353943);
const PANEL: Color = color!(0x24272e);
const CARD: Color = color!(0x24272e);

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
    pub fn tab_geometry(&self) -> (f32, usize, usize, usize, f32) {
        let room = (self.size.width - if self.lens { 318. } else { 282. }).max(65.);
        let count = ((room / 132.).floor().max(1.) as usize).min(self.tabs.len());
        let pinned = self
            .tabs
            .partition_point(|t| t.pinned)
            .min(count.saturating_sub(1));
        let first = (self.index + 1).saturating_sub(count) + pinned;
        let tab_width = ((room + 4.) / count as f32 - 4.).min(154.);
        (room, count, pinned, first, tab_width)
    }
    pub fn view(&self) -> Element<'_, Message> {
        let cfg = &self.cfg;
        let tab = &self.tabs[self.index];
        let pal = cfg.palette_for(self.active().theme.as_deref().unwrap_or(&cfg.theme.name));
        let accent = pal.accent;
        let mut tabs = row![].spacing(4).align_y(Center);
        let (_, count, pinned, first, tab_width) = self.tab_geometry();
        for (slot, i) in (0..pinned).chain(first..first + count - pinned).enumerate() {
            let t = &self.tabs[i];
            let active = i == self.index;
            let max_chars = ((tab_width - 75.) / 8.5).clamp(3., 32.) as usize;
            let shell = &self.shells[&t.focus];
            let mut title = self
                .tab_title(t)
                .chars()
                .filter(|c| !c.is_control())
                .take(max_chars + 1)
                .collect::<String>();
            if title.trim().is_empty()
                || (t.name.is_none()
                    && title.chars().count() > max_chars
                    && shell.name.chars().count() <= max_chars
                    && max_chars < 9)
            {
                title = shell.name.clone();
            }
            if title.chars().count() > max_chars {
                title = title.chars().take(max_chars - 1).chain(['…']).collect();
            }
            let status = t
                .panes
                .iter()
                .map(|(_, id)| self.shells[id].info.status)
                .max_by_key(|s| match *s {
                    "● " => 3,
                    "× " => 2,
                    "✓ " => 1,
                    _ => 0,
                })
                .unwrap_or_default();
            title.insert_str(0, status);
            let mut caption = row![].spacing(7).align_y(Center);
            if t.pinned {
                caption = caption.push(icon("pin", accent));
            }
            let caption =
                container(caption.push(text(title).size(14).wrapping(text::Wrapping::None)))
                    .padding([7, 11])
                    .width(tab_width - 31.)
                    .clip(true)
                    .style(move |_| container::Style {
                        text_color: Some(if active { TEXT } else { MUTED }),
                        ..Default::default()
                    });
            let tab = row![
                mouse_area(caption)
                    .interaction(Interaction::Pointer)
                    .on_press(Begin(i))
                    .on_double_click(Panel(Some(super::Panel::Rename(t.id)))),
                tool("close", "Close tab", CloseTab(t.focus), MUTED, false)
            ]
            .align_y(Center);
            let tab = mouse_area(tab).on_right_press(Panel(Some(super::Panel::TabMenu(
                t.id,
                (15. + slot as f32 * (tab_width + 4.)) as usize,
            ))));
            if let Some((at, t)) = self.util.closed
                && at == i
                && !cfg.reduced()
            {
                tabs = tabs.push(space().width(tab_width * (1. - self.slide_progress(t)).powi(3)))
            }
            tabs = tabs.push(tab);
        }
        let slot = |index: usize| index.min(count - 1) as f32;
        let mut x = slot(self.index);
        if let Some((from, start)) = self.tab_slide {
            let t = self.slide_progress(start);
            x += (slot(from) - x) * (1. - t).powi(3);
        }
        let glass = container(space().width(tab_width).height(32)).style(move |_| {
            let gradient = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI))
                .add_stop(0., Color::WHITE.scale_alpha(0.16))
                .add_stop(1., accent.scale_alpha(0.09));
            container::Style {
                background: Some(gradient.into()),
                border: iced::border::rounded(11)
                    .width(1.)
                    .color(Color::WHITE.scale_alpha(0.18)),
                ..Default::default()
            }
        });
        let track = container(glass)
            .padding(iced::Padding::default().left(x * (tab_width + 4.)))
            .width(count as f32 * (tab_width + 4.) - 4.);
        let strip = container(stack![track, tabs])
            .padding(3)
            .style(|_| surface(Color::BLACK.scale_alpha(0.14), 14.));
        let mut header = row![
            strip,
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
                .push(tool(
                    "min",
                    "Minimize",
                    Minimize,
                    Color::from_rgb8(235, 235, 235),
                    true,
                ))
                .push(tool(
                    if self.fullscreen { "restore" } else { "full" },
                    if self.fullscreen {
                        "Leave full screen"
                    } else {
                        "Full screen"
                    },
                    Action("fullscreen".into()),
                    Color::from_rgb8(235, 235, 235),
                    true,
                ))
                .push(tool(
                    "close",
                    "Close window",
                    Quit,
                    Color::from_rgb8(235, 235, 235),
                    true,
                ));
        }
        let panes = PaneGrid::new(&tab.panes, |_, id, _| {
            let s = &self.shells[id];
            let selected = tab.focus == *id;
            let grid = crate::grid::view(
                *id,
                &s.session,
                cfg,
                selected && self.terminal_focused(),
                s.theme.as_deref(),
                self.lens && self.panel.is_none(),
                if selected && self.terminal_focused() {
                    &s.info.suggestion
                } else {
                    ""
                },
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
        let mut body = column![];
        if !self.util.zen {
            body = body.push(container(header).padding([9, 12]))
        }
        if self.util.detach {
            body = body.push(text("    Release to detach into a new window").color(BLUE))
        }
        if tab.broadcast {
            body = body.push(chip(
                "Broadcasting to all panes  ·  Stop",
                Action("broadcast".into()),
                true,
                color!(0xffb768),
            ))
        }
        if self.panel == Some(super::Panel::Search) {
            body = body.push(
                container(
                    row![
                        text_input("Find", &self.query)
                            .id("query")
                            .on_input(Query)
                            .on_submit(Submit),
                        chip("Aa", Util(productivity::Msg::Case), self.util.case, accent),
                        chip(
                            ".*",
                            Util(productivity::Msg::Regex),
                            self.util.regex,
                            accent
                        ),
                        chip("Find", Submit, true, accent),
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
        if !self.util.zen
            && self.cfg.git_status
            && self.util.git_id == Some(self.pane_id())
            && !self.util.git.is_empty()
        {
            body = body.push(container(text(&self.util.git).size(12).color(MUTED)).padding([3, 14]))
        }
        let mut layers = stack![self.wallpaper(), body];

        let t = self.progress;
        let offset = if t >= 1. || cfg.reduced() {
            0.
        } else {
            (-6. * t).exp() * (8. * t).cos()
        };
        if matches!(
            self.panel,
            Some(
                super::Panel::Settings
                    | super::Panel::Tools
                    | super::Panel::Confirm
                    | super::Panel::Palette
                    | super::Panel::Tabs
                    | super::Panel::About
                    | super::Panel::Menu
                    | super::Panel::Context(..)
            )
        ) {
            let dropdown = self.panel == Some(super::Panel::Menu);
            let shade = if dropdown || matches!(self.panel, Some(super::Panel::Context(..))) {
                0.
            } else {
                0.26
            };
            layers = layers.push(opaque(
                mouse_area(
                    container(space())
                        .width(Fill)
                        .height(Fill)
                        .style(move |_| container::background(Color::BLACK.scale_alpha(shade))),
                )
                .on_press(Panel(None))
                .on_right_press(Panel(None)),
            ));
            let sheet = |_: &iced::Theme| surface(PANEL, 18.);
            let lift = offset * 15.;
            if let Some(super::Panel::Context(x, y)) = self.panel {
                let items = column![
                    self.edit_item("copy"),
                    self.edit_item("paste"),
                    rule::horizontal(1),
                    self.edit_item("select_all")
                ]
                .spacing(3);
                let menu = container(items)
                    .padding(7)
                    .width(234)
                    .style(|_| surface(PANEL, 12.));
                layers = layers.push(
                    container(opaque(menu)).padding(
                        iced::Padding::default()
                            .left(x.min(self.size.width - 244.).max(6.))
                            .top(y.min(self.size.height - 138.).max(6.)),
                    ),
                );
            } else if dropdown {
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
            } else if self.panel == Some(super::Panel::Settings) {
                layers = layers.push(container(opaque(self.settings())).center(Fill));
            } else if self.panel != Some(super::Panel::Palette) {
                let (content, w, h): (Element<'_, Message>, f32, f32) = match self.panel {
                    Some(super::Panel::Tools) => (self.tools_view(), 660., 470.),
                    Some(super::Panel::Confirm) => (self.confirm_view(), 420., 190.),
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
        if let Some(super::Panel::TabMenu(id, _) | super::Panel::Rename(id)) = self.panel
            && let Some(tab) = self.tabs.iter().find(|t| t.id == id)
        {
            layers = layers.push(opaque(
                mouse_area(space().width(Fill).height(Fill))
                    .on_press(Panel(None))
                    .on_right_press(Panel(None)),
            ));
            let sheet = |_: &iced::Theme| surface(PANEL, 12.);
            if let Some(super::Panel::TabMenu(_, x)) = self.panel {
                let menu = column![
                    chip(
                        if tab.pinned { "Unpin tab" } else { "Pin tab" },
                        PinTab(id),
                        false,
                        BLUE
                    )
                    .width(Fill),
                    chip(
                        "Rename tab",
                        Panel(Some(super::Panel::Rename(id))),
                        false,
                        BLUE
                    )
                    .width(Fill),
                    chip("Detach tab", Detach(id), false, BLUE).width(Fill)
                ]
                .spacing(2);
                layers = layers.push(
                    container(opaque(container(menu).padding(6).width(160).style(sheet)))
                        .padding(iced::Padding::default().left(x as f32).top(49.)),
                );
            } else {
                let content = column![
                    text("Rename tab").size(18),
                    text_input("Use shell title", &self.query)
                        .id("rename")
                        .on_input(Query)
                        .on_submit(Submit),
                    row![
                        space().width(Fill),
                        chip("Cancel", Panel(None), false, BLUE),
                        chip("Save", Submit, true, BLUE)
                    ]
                    .spacing(6)
                ]
                .spacing(12);
                layers = layers.push(
                    container(opaque(
                        container(content).width(350).padding(16).style(sheet),
                    ))
                    .center(Fill),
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
                if *runtime::LITE {
                    container::background(pal.background)
                } else {
                    surface(
                        pal.background.scale_alpha(self.opacity()),
                        cfg.window.radius,
                    )
                }
            })
            .into()
    }
    fn edit_item(&self, name: &'static str) -> Element<'_, Message> {
        let enabled = name != "copy"
            || self
                .active()
                .session
                .term
                .lock()
                .unwrap()
                .selection
                .as_ref()
                .is_some_and(|s| !s.is_empty());
        let color = if enabled {
            MUTED
        } else {
            MUTED.scale_alpha(0.45)
        };
        let key = self
            .cfg
            .keybindings
            .get(name)
            .map(|s| s.to_owned())
            .unwrap_or_default();
        button(
            row![
                icon(name, color),
                text(label(name))
                    .color(if enabled { TEXT } else { color })
                    .size(14),
                space().width(Fill),
                text(key).size(12).color(color)
            ]
            .spacing(9)
            .align_y(Center),
        )
        .on_press_maybe(enabled.then(|| Action(name.into())))
        .width(Fill)
        .style(tint(BLUE, false))
        .padding([7, 6])
        .into()
    }
    fn menu(&self) -> Column<'_, Message> {
        let a = BLUE;
        let mut list = column![
            self.edit_item("copy"),
            self.edit_item("paste"),
            rule::horizontal(1),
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
            ("keys", "tools"),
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
            let name = self
                .tab_title(t)
                .chars()
                .filter(|c| !c.is_control())
                .take(26)
                .collect::<String>();
            cards = cards.push(
                button(
                    column![
                        row![
                            icon(if t.pinned { "pin" } else { "terminal" }, a),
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
}
