use super::*;
use iced::{
    Border, Color, Element,
    widget::{button, container, svg, text, tooltip},
};

pub const LOGO: &[u8] = include_bytes!("../assets/glass.svg");

pub fn window_icon() -> Option<window::Icon> {
    let tree = resvg::usvg::Tree::from_data(LOGO, &Default::default()).ok()?;
    let mut pix = resvg::tiny_skia::Pixmap::new(256, 256)?;
    resvg::render(&tree, Default::default(), &mut pix.as_mut());
    window::icon::from_rgba(pix.take(), 256, 256).ok()
}

pub fn icon(name: &str, color: Color) -> svg::Svg<'static> {
    let path = match name {
        "copy" => "M9 9h11v12H9zM15 6V3H4v12h2",
        "paste" => "M9 5H5v16h14V5h-4M9 3h6v4H9zM9 12h6M9 16h4",
        "select_all" => "M3 8V3h5m8 0h5v5m0 8v5h-5M8 21H3v-5M8 8h8v8H8z",
        "resize" => "M5 19L19 5M12 19l7-7",
        "pin" => "M15 3l6 6-3 1-5 5v4l-8-8h4l5-5zM9 15l-6 6",
        "tabs" => {
            "M5 8h10a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2ZM8 4h11a2 2 0 0 1 2 2v10"
        }
        "menu" => "M4 6h16M4 12h16M4 18h11",
        "min" => "M5 15h14",
        "full" => {
            "M4 10V5a1 1 0 0 1 1-1h5m4 0h5a1 1 0 0 1 1 1v5m0 4v5a1 1 0 0 1-1 1h-5m-4 0H5a1 1 0 0 1-1-1v-5"
        }
        "restore" => "M4 10h6V4m4 0v6h6m0 4h-6v6m-4 0v-6H4",
        "close" => "M6 6l12 12M18 6 6 18",
        "plus" => "M12 4v16M4 12h16",
        "zoom" => "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 6 6M7 10h6m-3-3v6",
        "window" => "M5 4h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM3 9h18",
        "keys" => {
            "M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2ZM6 9h.1M10 9h.1M14 9h.1M18 9h.1M6 12h.1M10 12h.1M14 12h.1M18 12h.1M8 15h8"
        }
        "settings" => {
            "M4 6h7m4 0h5M4 12h3m4 0h9M4 18h9m4 0h3M15 6a2 2 0 1 1-4 0 2 2 0 1 1 4 0ZM11 12a2 2 0 1 1-4 0 2 2 0 1 1 4 0ZM17 18a2 2 0 1 1-4 0 2 2 0 1 1 4 0Z"
        }
        "about" => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM12 16v-5m0-4v.2",
        "type" => "M4 7V4h16v3M12 4v16m-4 0h8",
        "motion" => "M3 8h11a3 3 0 1 0-3-3M3 12h16a2 2 0 1 0-2-2M3 16h10a3 3 0 1 1-3 3",
        "theme" => {
            "M12 3a9 9 0 1 0 0 18c6 0-3-7 5-7 7 0 4-11-5-11ZM7 12h.2M9 8h.2M14 7h.2M17 10h.2"
        }
        "check" => "M4 12l5 5L20 6",
        _ => "M5 6l6 6-6 6m8 0h6",
    };
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{path}" stroke="white" stroke-width="1.9" stroke-linejoin="round" stroke-linecap="round" fill="none"/></svg>"#
    );
    svg(svg::Handle::from_memory(data.into_bytes()))
        .width(17)
        .height(17)
        .style(move |_, _| svg::Style { color: Some(color) })
}

pub fn tool<'a>(
    name: &str,
    label: &'static str,
    msg: Message,
    color: Color,
    filled: bool,
) -> Element<'a, Message> {
    let b = button(icon(name, color))
        .padding(7)
        .on_press(msg)
        .style(move |_, s| {
            let alpha = match s {
                button::Status::Hovered => 0.26,
                button::Status::Pressed => 0.36,
                _ if filled => 0.12,
                _ => 0.,
            };
            button::Style {
                background: Some(color.scale_alpha(alpha).into()),
                border: Border {
                    radius: if filled { 16. } else { 8. }.into(),
                    width: 0.,
                    color: color.scale_alpha(0.19),
                },
                ..Default::default()
            }
        });
    tooltip(
        b,
        container(text(label).size(12))
            .padding([5, 8])
            .style(container::dark),
        tooltip::Position::Bottom,
    )
    .delay(std::time::Duration::from_millis(450))
    .gap(6)
    .snap_within_viewport(true)
    .into()
}
