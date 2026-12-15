use gpui::{Image, ImageFormat, Img, Styled, Svg, img, px, rgb, svg};
use std::sync::{Arc, OnceLock};

pub fn icon(name: &str, size: f32, color: u32) -> Svg {
    let path = match name {
        "updir" => "M4 11l8-8 8 8M12 3v18",
        "house" => "M3 11l9-8 9 8v10h-6v-7H9v7H3z",
        "lock" => "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3M12 14v3",
        "eye" => "M2 12Q12 -3 22 12Q12 27 2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
        "open" => {
            "M3 9V6a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v1M2 19l2.5-8h18L20 19a1.5 1.5 0 0 1-1.5 1H3a1 1 0 0 1-1-1Z"
        }
        "folder" => "M2 7a2 2 0 0 1 2-2h5l3 3h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2Z",
        "archive" => "M5 8v11a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8M3 3h18v5H3zM10 12h4",
        "plus" => "M12 5v14M5 12h14",
        "pack" => "M5 8v11a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8M3 3h18v5H3zM12 11v7m-3.5-3.5h7",
        "undo" => "M8 5 3 10l5 5M3 10h11a6 6 0 0 1 0 12h-2",
        "help" => "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M9 9a3 3 0 1 1 5 2.2l-2 1.6v.8M12 17v.2",
        "close" => "M6 6l12 12M6 18 18 6",
        "min" => "M4 12h16",
        "max" => "M5 5h14v14H5Z",
        "restore" => "M5 8h11v11H5zM8 8V5h11v11h-3",
        "search" => "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0ZM15 15l6 6",
        "language" => {
            "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M2 12h20M12 2c-6 4-6 16 0 20 6-4 6-16 0-20Z"
        }
        "refresh" => "M20 5v6h-6M4 19v-6h6M5 9a8 8 0 0 1 15 1M4 14a8 8 0 0 0 15 1",
        "check" => "M4 12l5 5L20 6",
        "image" => {
            "M4 3h16q1 0 1 2v14q0 2-2 2H5q-2 0-2-2V5q0-2 1-2ZM3 17l6-6 4 4 3-3 5 5M17 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 1 1 3 0"
        }
        "code" => "M7 7l-5 5 5 5m10-10 5 5-5 5m-4-13-3 16",
        "file" => {
            "M6 2h8l5 5v13a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2ZM13 2v6h6M8 13h7M8 17h5"
        }
        "extract" => "M12 3v12m-5-5 5 5 5-5M3 15v4a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-4",
        "alert" => {
            "M12 8v5M12 17v.2M10.3 4a2 2 0 0 1 3.4 0L22 18a2 2 0 0 1-1.7 3H3.7A2 2 0 0 1 2 18Z"
        }
        "info" => "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 11v6M12 7v.2",
        "down" => "M6 9l6 6 6-6",
        "up" => "M6 15l6-6 6 6",
        "right" => "M9 6l6 6-6 6",
        "split" => "M4 6h16M4 12h16M4 18h16M9 3v18",
        "media" => "M3 6q0-2 2-2h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2ZM10 8l6 4-6 4Z",
        "shield" => "M12 2 3 6v5q1 7 9 11 8-4 9-11V6ZM8 12l3 3 5-6",
        "filter" => "M3 5h18l-7 8v6l-4 2v-8Z",
        _ => "",
    };
    let source = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{path}" fill="none" stroke="black" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    );
    svg()
        .data(source.as_bytes())
        .size(px(size))
        .flex_none()
        .text_color(rgb(color))
}
pub fn tool(name: &str, size: f32) -> Img {
    macro_rules! pic {
        ($name:literal) => {{
            static CACHE: OnceLock<Arc<Image>> = OnceLock::new();
            CACHE
                .get_or_init(|| {
                    Arc::new(Image::from_bytes(
                        ImageFormat::Png,
                        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".png")).to_vec(),
                    ))
                })
                .clone()
        }};
    }
    let png = match name {
        "open" => pic!("open"),
        "new" => pic!("new"),
        "copy" => pic!("copy"),
        "extract" => pic!("extract"),
        "test" => pic!("test"),
        "view" => pic!("view"),
        "find" => pic!("find"),
        "undo" => pic!("undo"),
        "shell" => pic!("shell"),
        "flat" => pic!("flat"),
        "folder" => pic!("folder"),
        _ => pic!("open"),
    };
    img(png).size(px(size)).flex_none()
}
pub fn art(mark: bool) -> Img {
    static MARK: OnceLock<Arc<Image>> = OnceLock::new();
    static DROP: OnceLock<Arc<Image>> = OnceLock::new();
    let (cache, bytes): (_, &[u8]) = if mark {
        (&MARK, include_bytes!(concat!(env!("OUT_DIR"), "/mark.png")))
    } else {
        (&DROP, include_bytes!(concat!(env!("OUT_DIR"), "/drop.png")))
    };
    img(cache
        .get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_owned())))
        .clone())
}
