use super::*;
use iced::widget::column;
use productivity::{Msg, Page as Section};
impl App {
    pub(super) fn confirm_view(&self) -> Element<'_, Message> {
        if let Some((_, s)) = &self.util.paste {
            return column![
                text("Paste multiple lines?").size(20),
                text("The shell may immediately run these commands.").size(14),
                text(
                    s.chars()
                        .take(80)
                        .collect::<String>()
                        .replace(['\n', '\r'], " ↵ ")
                )
                .font(iced::Font::MONOSPACE)
                .size(12)
                .wrapping(text::Wrapping::None),
                space().height(Fill),
                row![
                    space().width(Fill),
                    chip("Cancel", Panel(None), false, BLUE),
                    chip("Paste", Util(Msg::Paste), true, BLUE)
                ]
                .spacing(8)
            ]
            .spacing(8)
            .into();
        }
        column![
            text("Close running processes?").size(20),
            text("Closing will stop jobs in the selected terminal sessions.")
                .size(15)
                .color(MUTED),
            space().height(Fill),
            row![
                space().width(Fill),
                chip("Cancel", Panel(None), false, BLUE),
                chip("Close anyway", Util(Msg::Confirm), true, color!(0xff9286))
            ]
            .spacing(8)
        ]
        .spacing(12)
        .into()
    }
    pub(super) fn tools_view(&self) -> Element<'_, Message> {
        let u = &self.util;
        let mut nav = row![].spacing(3);
        for (p, label) in [
            (Section::Actions, "Tools"),
            (Section::History, "History"),
            (Section::Snippets, "Snippets"),
            (Section::Ssh, "SSH"),
        ] {
            nav = nav.push(chip(label, Util(Msg::Page(p)), p == u.page, BLUE))
        }
        let mut body = column![
            nav.push(space().width(Fill))
                .push(tool("close", "Close", Panel(None), MUTED, false)),
            rule::horizontal(1)
        ]
        .spacing(12);
        let mut list = column![].spacing(6);
        match u.page {
            Section::Actions => {
                for name in [
                    "zoom_pane",
                    "broadcast",
                    "zen",
                    "detach_tab",
                    "split_right",
                    "split_down",
                    "command_palette",
                    "settings",
                ] {
                    let key = self.cfg.keybindings.get(name).cloned().unwrap_or_default();
                    list = list.push(
                        button(row![
                            text(label(name)).size(15),
                            space().width(Fill),
                            text(key).size(13).color(MUTED)
                        ])
                        .padding(9)
                        .width(Fill)
                        .style(tint(BLUE, false))
                        .on_press(Action(name.into())),
                    )
                }
                list = list.push(chip(
                    if !self.cfg.suggestions {
                        "Enable inline suggestions"
                    } else {
                        "Disable inline suggestions"
                    },
                    Util(Msg::Suggest),
                    false,
                    BLUE,
                ))
            }
            Section::History => {
                let results = u
                    .history
                    .iter()
                    .filter(|s| history::matches(&self.query, s))
                    .take(80);
                let mut input = text_input("Find a previous command", &self.query)
                    .id("filter")
                    .on_input(Query);
                if let Some(s) = results.clone().next() {
                    input = input.on_submit(Util(Msg::Use(s.clone())))
                } else {
                    list =
                        list.push(text("No matching commands in saved shell history.").color(MUTED))
                }
                body = body.push(input).push(
                    text("Select a command to insert it without running it.")
                        .size(13)
                        .color(MUTED),
                );
                for s in results {
                    list = list.push(
                        button(text(s).font(iced::Font::MONOSPACE).size(14))
                            .padding(9)
                            .width(Fill)
                            .style(tint(BLUE, false))
                            .on_press(Util(Msg::Use(s.clone()))),
                    )
                }
            }
            Section::Ssh | Section::Snippets => {
                let ssh = u.page == Section::Ssh;
                list = list
                    .push(
                        text(if ssh {
                            "Connect in a new tab using OpenSSH and your normal credentials."
                        } else {
                            "Insert saved commands without running them. Avoid storing secrets."
                        })
                        .color(MUTED)
                        .size(14),
                    )
                    .push(
                        text_input("Name", &u.name)
                            .id("entry")
                            .on_input(|v| Util(Msg::Name(v))),
                    )
                    .push(
                        row![
                            text_input(
                                if ssh {
                                    "user@host or SSH alias"
                                } else {
                                    "Command"
                                },
                                &u.value
                            )
                            .on_input(|v| Util(Msg::Value(v)))
                            .on_submit(Util(Msg::Save)),
                            chip("Save", Util(Msg::Save), true, BLUE)
                        ]
                        .spacing(8),
                    )
                    .push(space().height(6));
                for (n, v) in u.entries() {
                    list = list.push(
                        row![
                            button(
                                column![text(n).size(15), text(v).color(MUTED).size(13)].spacing(4)
                            )
                            .width(Fill)
                            .style(tint(BLUE, false))
                            .on_press(Util(Msg::Use(v.clone()))),
                            chip("Edit", Util(Msg::Edit(n.clone(), v.clone())), false, BLUE),
                            chip("Delete", Util(Msg::Delete(n.clone())), false, MUTED)
                        ]
                        .align_y(Center),
                    )
                }
            }
        }
        body.push(scrollable(list.padding([0, 8])).height(Fill))
            .into()
    }
}
