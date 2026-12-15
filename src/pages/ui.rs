use super::{
    icons::{art, icon, tool},
    model::*,
};
use gpui::{
    Context, Div, ExternalPaths, FontWeight, Image, ImageFormat, KeyDownEvent, ObjectFit, Role,
    Stateful, StyledImage, Toggled, Window, WindowControlArea, div, img, prelude::*, px, relative,
    rgb, rgba, uniform_list,
};
use zipturn::{
    features::{
        Preview,
        listing::{Listing, Sort},
    },
    shared::bytes,
};

const INK: u32 = 0x172b32;
const SECOND: u32 = 0x576a75;
const MUTED: u32 = 0x687b87;
const EDGE: u32 = 0xdde5e9;
const WASH: u32 = 0xf5f8fa;
const HOVER: u32 = 0xeaf0f3;
const WHITE: u32 = 0xffffff;
const GREEN: u32 = 0x007665;
const MINT: u32 = 0xe0f6f0;
const AMBER: u32 = 0x985502;

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Primary,
    Border,
    Tool,
    Ghost,
    Off,
    Warn,
}
use Style::*;
fn row() -> Div {
    div().flex().flex_row().items_center()
}
fn col() -> Div {
    div().flex().flex_col()
}
fn space() -> Div {
    div().flex_1().min_w_0()
}
fn label(s: impl Into<String>, size: f32, fg: u32) -> Div {
    div()
        .text_size(px(size))
        .text_color(rgb(fg))
        .line_height(px(size + 6.))
        .child(s.into())
}
fn heavy(s: impl Into<String>, size: f32, fg: u32) -> Div {
    label(s, size, fg).font_weight(FontWeight::SEMIBOLD)
}
fn line() -> Div {
    div().h(px(1.)).bg(rgb(EDGE)).w_full().flex_none()
}
fn keycap(text: &str) -> Div {
    label(text, 12., SECOND)
        .bg(rgb(WHITE))
        .border_1()
        .border_color(rgb(EDGE))
        .rounded(px(5.))
        .px(px(6.))
        .py(px(1.))
}
fn button(
    cx: &Context<Desk>,
    id: &'static str,
    text: &str,
    glyph: &str,
    cmd: Cmd,
    style: Style,
) -> Stateful<Div> {
    let (bg, fg, border, hover) = match style {
        Primary => (GREEN, WHITE, GREEN, 0x005f52),
        Border => (WHITE, INK, 0xcddadd, 0xf2f7f7),
        Tool => (0, SECOND, 0, HOVER),
        Ghost => (0, GREEN, 0, MINT),
        Off => (0xe9eff0, 0x718387, 0xe9eff0, 0xe9eff0),
        Warn => (0xa85011, WHITE, 0xa85011, 0x873704),
    };
    let flat = matches!(style, Tool | Ghost);
    let mut b = row()
        .id(id)
        .role(Role::Button)
        .aria_label(if text.is_empty() {
            id.to_string()
        } else {
            text.to_string()
        })
        .flex_none()
        .justify_center()
        .gap(px(8.))
        .h(px(if flat { 33. } else { 40. }))
        .px(px(if text.is_empty() {
            7.
        } else if flat {
            10.
        } else {
            16.
        }))
        .rounded(px(8.))
        .border_1()
        .border_color(if border == 0 { rgba(0) } else { rgb(border) })
        .when(bg != 0, |b| b.bg(rgb(bg)))
        .whitespace_nowrap()
        .when(!glyph.is_empty(), |b| {
            b.child(icon(glyph, if flat { 17. } else { 18. }, fg))
        })
        .when(!text.is_empty(), |b| {
            b.child(heavy(text, if flat { 13. } else { 14. }, fg))
        });
    if style != Off {
        b = b
            .focusable()
            .tab_stop(true)
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(hover)))
            .focus_visible(|s| s.border_color(rgb(0x55bea9)))
            .on_key_down(cx.listener(move |desk, e: &KeyDownEvent, w, cx| {
                if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    desk.dispatch(cmd, w, cx);
                }
            }))
            .on_click(cx.listener(move |desk, _, w, cx| desk.dispatch(cmd, w, cx)));
    }
    b
}
fn tick(checked: bool, mixed: bool) -> Div {
    let on = checked || mixed;
    row()
        .justify_center()
        .size(px(17.))
        .flex_none()
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(if on { GREEN } else { 0xb3c2c8 }))
        .bg(rgb(if on { GREEN } else { WHITE }))
        .when(on, |d| {
            d.child(icon(if mixed { "min" } else { "check" }, 14., WHITE))
        })
}

struct Rail(gpui::WeakEntity<Desk>);

impl gpui::UniformListDecoration for Rail {
    fn compute(
        &self,
        _: std::ops::Range<usize>,
        bounds: gpui::Bounds<gpui::Pixels>,
        offset: gpui::Point<gpui::Pixels>,
        height: gpui::Pixels,
        count: usize,
        _: &mut Window,
        _: &mut gpui::App,
    ) -> gpui::AnyElement {
        let view = bounds.size.height;
        let content = height * count as f32;
        if content <= view || view <= px(32.) {
            return div().into_any_element();
        }
        let knob = (view * (view / content)).max(px(28.));
        let ratio = (content - view) / (view - knob);
        let y = ((-offset.y) / ratio).clamp(px(0.), view - knob);
        let desk = self.0.clone();
        div()
            .size_full()
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .h(view)
                    .w(px(12.))
                    .bg(rgb(WASH))
                    .id("rail")
                    .occlude()
                    .cursor_pointer()
                    .on_mouse_down(gpui::MouseButton::Left, move |e, _, cx| {
                        let _ = desk.update(cx, |d, cx| {
                            let pos = e.position.y - bounds.origin.y;
                            let delta = if pos >= y && pos <= y + knob {
                                pos - y
                            } else {
                                knob / 2.
                            };
                            d.press = None;
                            d.scroll_drag = Some((bounds.origin.y + delta, ratio));
                            d.scroll.0.borrow().base_handle.set_offset(gpui::point(
                                px(0.),
                                -(pos - delta).clamp(px(0.), view - knob) * ratio,
                            ));
                            cx.notify();
                        });
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .id("thumb")
                            .absolute()
                            .top(y)
                            .right(px(3.))
                            .w(px(6.))
                            .h(knob)
                            .rounded(px(3.))
                            .bg(rgb(0xacbdc9))
                            .hover(|s| s.bg(rgb(0x8397aa))),
                    ),
            )
            .into_any_element()
    }
}

impl Desk {
    fn chrome(&self, w: &Window, cx: &Context<Self>) -> Div {
        let l = self.lang;
        let mut bar = row()
            .h(px(46.))
            .w_full()
            .flex_none()
            .bg(rgb(0xf2f6fa))
            .border_b_1()
            .border_color(rgb(EDGE))
            .pl(px(16.))
            .child(
                row()
                    .window_control_area(WindowControlArea::Drag)
                    .h_full()
                    .gap(px(8.))
                    .pr(px(16.))
                    .child(art(true).size(px(25.)))
                    .child(heavy("Zipturn", 17., INK).font_weight(FontWeight::BOLD)),
            );
        if let Some(v) = &self.view {
            bar = bar
                .child(div().w(px(1.)).h(px(18.)).mr(px(14.)).bg(rgb(0xcfd9e0)))
                .child(
                    label(
                        v.zip.path.file_name().unwrap_or_default().to_string_lossy(),
                        13.,
                        SECOND,
                    )
                    .truncate()
                    .max_w(px(298.))
                    .window_control_area(WindowControlArea::Drag),
                );
        }
        bar = bar
            .child(
                space()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(button(
                cx,
                "language",
                l.t("EN", "RU"),
                "language",
                Cmd::Language,
                Tool,
            ))
            .child(button(cx, "help", "", "help", Cmd::Help, Tool))
            .child(div().w(px(1.)).h(px(19.)).mx(px(10.)).bg(rgb(EDGE)));
        for (index, glyph, area) in [
            (0, "min", WindowControlArea::Min),
            (
                1,
                if w.is_maximized() { "restore" } else { "max" },
                WindowControlArea::Max,
            ),
            (2, "close", WindowControlArea::Close),
        ] {
            bar = bar.child(
                row()
                    .id(("window", index as usize))
                    .h_full()
                    .w(px(44.))
                    .justify_center()
                    .window_control_area(area)
                    .hover(move |s| s.bg(rgb(if index == 2 { 0xffe1e1 } else { HOVER })))
                    .child(icon(glyph, 17., INK))
                    .on_click(cx.listener(move |d, _, win, cx| match index {
                        0 => win.minimize_window(),
                        1 => win.zoom_window(),
                        _ => {
                            if d.task.is_none() && !d.dragging {
                                win.remove_window();
                                cx.notify();
                            }
                        }
                    })),
            );
        }
        bar
    }
    fn ribbon(&self, cx: &Context<Self>) -> Div {
        let l = self.lang;
        let sep = || {
            div()
                .w(px(1.))
                .h(px(42.))
                .mx(px(7.))
                .bg(rgb(EDGE))
                .flex_none()
        };
        let tile = |name: &'static str, text: &'static str, cmd: Cmd, enabled: bool| {
            let active = name == "flat" && self.view.as_ref().is_some_and(|v| v.flat);
            col()
                .id(name)
                .w(px(86.))
                .h(px(70.))
                .flex_shrink(1.)
                .items_center()
                .justify_center()
                .gap(px(3.))
                .rounded(px(7.))
                .role(Role::Button)
                .aria_label(text)
                .when(active, |d| d.bg(rgb(MINT)))
                .when(!enabled, |d| d.opacity(0.39))
                .when(enabled, |d| {
                    d.cursor_pointer()
                        .tab_stop(true)
                        .focusable()
                        .hover(|s| s.bg(rgb(0xeaf2fa)))
                        .focus_visible(|s| s.bg(rgb(MINT)))
                        .on_key_down(cx.listener(move |desk, e: &KeyDownEvent, w, cx| {
                            if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                                cx.stop_propagation();
                                desk.dispatch(cmd, w, cx);
                            }
                        }))
                        .on_click(cx.listener(move |desk, _, w, cx| desk.dispatch(cmd, w, cx)))
                })
                .child(tool(name, 35.))
                .child(heavy(text, 12.5, if active { GREEN } else { INK }))
        };
        let open = self.view.is_some();
        let chosen = self
            .view
            .as_ref()
            .is_some_and(|v| v.count > 0 && !v.rows.is_empty());
        let mut bar = row()
            .w_full()
            .h(px(83.))
            .flex_none()
            .px(px(10.))
            .gap(px(1.))
            .border_b_1()
            .border_color(rgb(EDGE))
            .child(tile("open", l.t("Открыть", "Open"), Cmd::Open, true))
            .child(tile("new", l.t("Создать", "New ZIP"), Cmd::Create, true));
        if open {
            bar = bar
                .child(sep())
                .child(tile(
                    "extract",
                    l.t("Извлечь", "Extract"),
                    Cmd::Start,
                    chosen,
                ))
                .child(tile("test", l.t("Проверить", "Test"), Cmd::Test, true))
                .child(tile(
                    "view",
                    l.t("Просмотр", "View"),
                    Cmd::Inspect,
                    self.view.as_ref().is_some_and(|v| !v.rows.is_empty()),
                ))
                .child(tile("find", l.t("Найти", "Find"), Cmd::Search, true))
                .child(sep())
                .child(tile(
                    "copy",
                    l.t("Копировать", "Copy"),
                    Cmd::Copy,
                    self.view.as_ref().is_some_and(|v| !v.rows.is_empty()),
                ))
                .child(tile(
                    "undo",
                    l.t("Отменить", "Undo"),
                    Cmd::Undo,
                    !self.history.is_empty(),
                ));
        }
        bar = bar.child(space());
        if open {
            bar = bar
                .child(tile("flat", l.t("Списком", "Flat view"), Cmd::Flat, true))
                .child(sep());
        }
        bar.child(tile(
            "shell",
            l.t("Проводник", "Explorer"),
            Cmd::Shell,
            true,
        ))
    }
    fn welcome(&self, cx: &Context<Self>) -> Div {
        let l = self.lang;
        let short = |keys: &str, name: &str| {
            row()
                .gap(px(8.))
                .child(keycap(keys))
                .child(label(name, 12.5, SECOND))
        };
        let format = |ext: &str, tint: u32| {
            row()
                .gap(px(6.))
                .child(icon("archive", 16., tint))
                .child(heavy(ext, 12.5, SECOND))
        };
        col()
            .flex_1()
            .min_h_0()
            .bg(rgb(WHITE))
            .child(
                row()
                    .w_full()
                    .h(px(50.))
                    .flex_none()
                    .px(px(19.))
                    .gap(px(12.))
                    .border_b_1()
                    .border_color(rgb(EDGE))
                    .child(
                        button(
                            cx,
                            "integrate",
                            l.t("Проводник Windows", "Windows Explorer"),
                            "",
                            Cmd::Shell,
                            Tool,
                        )
                        .flex_row_reverse()
                        .child(tool("shell", 19.)),
                    )
                    .child(space())
                    .when(!self.history.is_empty(), |d| {
                        d.child(button(
                            cx,
                            "undo-home",
                            l.t("Отменить распаковку", "Undo extraction"),
                            "undo",
                            Cmd::Undo,
                            Ghost,
                        ))
                    })
                    .child(button(
                        cx,
                        "formats",
                        l.t("Поддерживаемые форматы", "Supported formats"),
                        "info",
                        Cmd::Help,
                        Tool,
                    )),
            )
            .child(
                col()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .justify_center()
                    .child(art(false).w(px(270.)).h(px(166.)).mb(px(12.)))
                    .child(heavy(
                        l.t("Перетащите архив сюда", "Drop an archive here"),
                        28.,
                        INK,
                    ))
                    .child(
                        label(
                            l.t(
                                "Или перетащите файлы и папки, чтобы создать ZIP",
                                "Or drop files and folders to create a ZIP",
                            ),
                            15.,
                            SECOND,
                        )
                        .mt(px(7.)),
                    )
                    .child(
                        row()
                            .mt(px(24.))
                            .gap(px(12.))
                            .child(
                                button(
                                    cx,
                                    "open-home",
                                    l.t("Открыть архив", "Open archive"),
                                    "open",
                                    Cmd::Open,
                                    Primary,
                                )
                                .h(px(43.))
                                .px(px(21.)),
                            )
                            .child(
                                button(
                                    cx,
                                    "create-home",
                                    l.t("Создать ZIP", "New ZIP"),
                                    "pack",
                                    Cmd::Create,
                                    Border,
                                )
                                .h(px(43.))
                                .px(px(21.)),
                            ),
                    )
                    .child(
                        row()
                            .mt(px(33.))
                            .gap(px(19.))
                            .child(format("ZIP", GREEN))
                            .child(format("RAR", 0x9164ce))
                            .child(format("7Z", 0x3c7ac4))
                            .child(format("TAR", AMBER))
                            .child(format("GZ", 0xb95637))
                            .child(format("ISO", 0x487783)),
                    ),
            )
            .child(
                row()
                    .justify_center()
                    .h(px(46.))
                    .flex_none()
                    .bg(rgb(WASH))
                    .border_t_1()
                    .border_color(rgb(EDGE))
                    .gap(px(32.))
                    .child(short("Ctrl+O", l.t("Открыть", "Open")))
                    .child(short("Ctrl+N", l.t("Создать", "New ZIP")))
                    .child(short(
                        "Ctrl+Z",
                        l.t("Отменить распаковку", "Undo extraction"),
                    )),
            )
    }

    fn header(&self, v: &Listing, cx: &Context<Self>) -> Div {
        let l = self.lang;
        let name = v
            .zip
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let search_text = if v.filter.is_empty() && !self.search {
            l.t("Найти в архиве", "Filter files").to_owned()
        } else {
            format!("{}{}", v.filter, if self.search { "│" } else { "" })
        };
        let crumb = |level: usize, title: String| {
            row()
                .id(("crumb", level))
                .px(px(6.))
                .h(px(26.))
                .rounded(px(4.))
                .cursor_pointer()
                .min_w_0()
                .max_w(px(235.))
                .role(Role::Button)
                .aria_label(title.clone())
                .hover(|s| s.bg(rgb(0xe6f1fa)))
                .on_click(cx.listener(move |d, _, w, cx| d.dispatch(Cmd::Up(level), w, cx)))
                .child(heavy(title, 13., INK).truncate())
        };
        let mut path = row()
            .flex_1()
            .h(px(33.))
            .min_w_0()
            .bg(rgb(WHITE))
            .border_1()
            .border_color(rgb(0xcdd9e0))
            .rounded(px(6.))
            .pl(px(9.))
            .pr(px(3.))
            .gap(px(3.))
            .child(icon("archive", 17., GREEN))
            .child(crumb(0, name));
        let parts = v
            .cwd
            .split('/')
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>();
        let begin = parts.len().saturating_sub(3);
        if begin > 0 {
            path = path.child(crumb(begin, "…".into()));
        }
        for (i, p) in parts.iter().enumerate().skip(begin) {
            path = path
                .child(icon("right", 13., MUTED))
                .child(crumb(i + 1, p.to_string()));
        }
        path = path
            .child(space())
            .child(button(cx, "Refresh", "", "refresh", Cmd::Refresh, Tool).size(px(28.)));
        row()
            .h(px(53.))
            .w_full()
            .flex_none()
            .px(px(12.))
            .gap(px(9.))
            .bg(rgb(WASH))
            .border_b_1()
            .border_color(rgb(EDGE))
            .child(button(
                cx,
                "Up",
                "",
                if v.cwd.is_empty() && self.parents.is_empty() {
                    "house"
                } else {
                    "updir"
                },
                Cmd::Back,
                Tool,
            ))
            .child(path)
            .child(
                row()
                    .id("search")
                    .w(px(221.))
                    .h(px(33.))
                    .px(px(9.))
                    .gap(px(7.))
                    .bg(rgb(WHITE))
                    .border_1()
                    .border_color(rgb(if self.search { GREEN } else { 0xcdd9e0 }))
                    .rounded(px(6.))
                    .cursor_text()
                    .role(Role::SearchInput)
                    .aria_label(l.t("Найти в архиве", "Filter files"))
                    .on_click(cx.listener(|d, _, w, cx| d.dispatch(Cmd::Search, w, cx)))
                    .child(icon("search", 16., SECOND))
                    .child(
                        label(
                            search_text,
                            13.,
                            if v.filter.is_empty() { SECOND } else { INK },
                        )
                        .flex_1()
                        .truncate(),
                    )
                    .when(v.filter.is_empty() && !self.search, |d| {
                        d.child(label("Ctrl+F", 12., MUTED))
                    })
                    .when(!v.filter.is_empty(), |d| {
                        d.child(
                            row()
                                .id("clear-search")
                                .size(px(20.))
                                .cursor_pointer()
                                .justify_center()
                                .on_click(cx.listener(|d, _, w, cx| {
                                    cx.stop_propagation();
                                    d.dispatch(Cmd::ClearSearch, w, cx);
                                }))
                                .child(icon("close", 14., SECOND)),
                        )
                    }),
            )
            .child(button(cx, "Close archive", "", "close", Cmd::Close, Tool))
    }

    fn table_head(&self, v: &Listing, cx: &Context<Self>) -> Div {
        let l = self.lang;
        let heading = |id: &'static str, text: &str, order: Sort| {
            row()
                .id(id)
                .h_full()
                .gap(px(5.))
                .cursor_pointer()
                .on_click(cx.listener(move |d, _, w, cx| d.dispatch(Cmd::Sort(order), w, cx)))
                .child(heavy(text, 12.5, SECOND))
                .when(v.sort == order, |el| {
                    el.child(icon(if v.descending { "down" } else { "up" }, 13., GREEN))
                })
        };
        row()
            .h(px(35.))
            .flex_none()
            .bg(rgb(0xf9fbfc))
            .border_b_1()
            .border_color(rgb(EDGE))
            .pr(px(18.))
            .child(
                row()
                    .id("select-all")
                    .w(px(46.))
                    .h_full()
                    .justify_center()
                    .cursor_pointer()
                    .aria_label(l.t("Выбрать видимые файлы", "Select visible items"))
                    .role(Role::CheckBox)
                    .aria_toggled(if v.explicit && v.visible_selected > 0 {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .child(tick(
                        v.explicit && v.visible_selected > 0,
                        v.explicit
                            && v.visible_selected > 0
                            && v.visible_selected != v.visible.len(),
                    ))
                    .on_click(cx.listener(|d, _, w, cx| d.dispatch(Cmd::Select, w, cx))),
            )
            .child(heading("sort-name", l.t("Имя", "Name"), Sort::Path).flex_1())
            .child(
                heading("sort-size", l.t("Размер", "Size"), Sort::Size)
                    .w(px(109.))
                    .justify_end(),
            )
            .when(v.zip.format == "ZIP", |d| {
                d.child(
                    heading("sort-packed", l.t("Сжато", "Packed"), Sort::Packed)
                        .w(px(109.))
                        .justify_end(),
                )
            })
            .child(
                heavy(l.t("Тип", "Type"), 12.5, SECOND)
                    .ml(px(32.))
                    .w(px(105.)),
            )
            .child(heading("sort-date", l.t("Изменён", "Modified"), Sort::Date).w(px(142.)))
    }
    fn item(&self, row_index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let v = self.view.as_ref().unwrap();
        let l = self.lang;
        let record = &v.rows[row_index];
        let i = record.id;
        let f = &v.zip.items[i];
        let is_folder = record.is_dir() || f.folder;
        let path = record.directory.as_deref().unwrap_or(&f.path);
        let name = if v.flat || !v.filter.is_empty() || v.only_conflicts {
            path
        } else {
            path.rsplit('/').next().unwrap_or(path)
        };
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        let (glyph, tint) = match ext.as_str() {
            "jpg" | "png" | "webp" | "jpeg" | "gif" | "bmp" | "avif" | "svg" => ("image", 0x8756bf),
            "ts" | "js" | "rs" | "toml" | "html" | "py" | "css" | "yaml" | "json" | "xml"
            | "cpp" | "go" => ("code", GREEN),
            "zip" | "7z" | "gz" | "rar" | "tar" | "jar" | "iso" => ("archive", 0xb47416),
            "mp4" | "avi" | "mp3" | "mov" | "mkv" | "wav" => ("media", 0xb0437b),
            "pdf" => ("file", 0xc45043),
            "exe" | "msi" | "dll" => ("split", 0x506178),
            _ => ("file", 0x377bb9),
        };
        let kind = if is_folder {
            l.t("Папка", "Folder").to_owned()
        } else if ext.is_empty() {
            l.t("Файл", "File").to_owned()
        } else {
            ext.to_uppercase()
        };
        let date = if record.is_dir() {
            String::new()
        } else {
            f.modified
                .and_then(|ts| time::OffsetDateTime::from_unix_timestamp(ts).ok())
                .map(|t| {
                    format!(
                        "{:02}.{:02}.{}   {:02}:{:02}",
                        t.day(),
                        u8::from(t.month()),
                        t.year(),
                        t.hour(),
                        t.minute()
                    )
                })
                .unwrap_or_default()
        };
        let written = !v.replace
            && !self.written.is_empty()
            && if record.is_dir() {
                record
                    .members
                    .iter()
                    .all(|&id| self.written.get(id) == Some(&true))
            } else {
                self.written.get(i) == Some(&true)
            };
        let cursor = v.cursor == row_index;
        let checked = v.explicit && record.marked == record.count();
        let selected = checked;
        row()
            .id(("item", i))
            .w_full()
            .h(px(36.))
            .pr(px(18.))
            .bg(rgb(if cursor {
                0xe0f3f0
            } else if selected {
                0xf1faf8
            } else {
                WHITE
            }))
            .border_b_1()
            .border_color(rgb(0xf0f3f6))
            .cursor_pointer()
            .role(Role::ListItem)
            .aria_label(path.to_owned())
            .hover(|d| d.bg(rgb(0xeaf3fb)))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |d, e: &gpui::MouseDownEvent, _, _| {
                    if d.modal.is_none() && d.task.is_none() && !d.dragging {
                        d.press = Some((row_index, e.position));
                    }
                }),
            )
            .on_click(cx.listener(move |d, e: &gpui::ClickEvent, w, cx| {
                let cmd = if e.click_count() >= 2 {
                    Cmd::Preview(row_index)
                } else if e.modifiers().shift {
                    Cmd::Range(row_index)
                } else if e.modifiers().control {
                    Cmd::Toggle(row_index)
                } else {
                    Cmd::Click(row_index)
                };
                d.dispatch(cmd, w, cx);
            }))
            .child(
                row()
                    .id(("check", i))
                    .w(px(46.))
                    .h_full()
                    .flex_none()
                    .justify_center()
                    .role(Role::CheckBox)
                    .aria_label(name.to_owned())
                    .aria_toggled(if checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .on_click(cx.listener(move |d, _, w, cx| {
                        cx.stop_propagation();
                        d.dispatch(Cmd::Toggle(row_index), w, cx);
                    }))
                    .child(tick(checked, v.explicit && record.marked > 0 && !checked)),
            )
            .when(is_folder, |d| d.child(tool("folder", 21.)))
            .when(!is_folder, |d| {
                d.child(
                    row()
                        .w(px(21.))
                        .justify_center()
                        .child(icon(glyph, 18., tint)),
                )
            })
            .child(
                label(name, 13.5, INK)
                    .ml(px(9.))
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            )
            .when(record.conflicts > 0 && !written, |d| {
                d.when(!record.is_dir() && v.plan.existing_size(i).is_some(), |d| {
                    d.child(
                        label(
                            format!(
                                "{} {}",
                                l.t("В папке", "Existing"),
                                bytes(v.plan.existing_size(i).unwrap_or(0), l)
                            ),
                            12.,
                            AMBER,
                        )
                        .mr(px(6.)),
                    )
                })
                .child(icon("alert", 15., AMBER))
            })
            .when(written, |d| d.child(icon("check", 16., GREEN)))
            .child(
                label(
                    if is_folder && record.size == 0 {
                        String::new()
                    } else {
                        bytes(record.size, l)
                    },
                    13.,
                    SECOND,
                )
                .w(px(109.))
                .text_right(),
            )
            .when(v.zip.format == "ZIP", |d| {
                d.child(
                    label(
                        if f.folder {
                            String::new()
                        } else {
                            bytes(record.packed, l)
                        },
                        13.,
                        SECOND,
                    )
                    .w(px(109.))
                    .text_right(),
                )
            })
            .child(label(kind, 12., SECOND).ml(px(32.)).w(px(105.)).truncate())
            .child(label(date, 12.5, SECOND).w(px(142.)))
    }

    fn workspace(&self, v: &Listing, cx: &Context<Self>) -> Div {
        let l = self.lang;
        let mut files = col()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(self.ribbon(cx))
            .child(self.header(v, cx));
        let filtered = !v.filter.is_empty() || v.only_conflicts;
        if filtered {
            files = files.child(
                row()
                    .flex_none()
                    .h(px(37.))
                    .px(px(15.))
                    .gap(px(12.))
                    .bg(rgb(0xeaf5f9))
                    .child(heavy(
                        format!(
                            "{} {}",
                            if v.only_conflicts {
                                l.t("Совпадения", "Existing files")
                            } else {
                                l.t("Найдено", "Found")
                            },
                            v.visible.len()
                        ),
                        13.,
                        INK,
                    ))
                    .child(space())
                    .when(!v.visible.is_empty(), |d| {
                        d.child(button(
                            cx,
                            "matches",
                            l.t("Выбрать только найденные", "Select matches only"),
                            "check",
                            Cmd::Matches,
                            Ghost,
                        ))
                    })
                    .child(button(
                        cx,
                        "reset-filter",
                        l.t("Сбросить", "Reset"),
                        "close",
                        Cmd::ClearSearch,
                        Tool,
                    )),
            );
        }
        files = files.child(self.table_head(v, cx));
        if v.rows.is_empty() {
            files = files.child(
                col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(10.))
                    .child(icon("search", 28., MUTED))
                    .child(heavy(l.t("Ничего не найдено", "No matches"), 16., INK))
                    .child(button(
                        cx,
                        "clear",
                        l.t("Сбросить поиск", "Clear search"),
                        "",
                        Cmd::ClearSearch,
                        Ghost,
                    )),
            );
        } else {
            files = files.child(
                uniform_list(
                    "contents",
                    v.rows.len(),
                    cx.processor(|desk, range: std::ops::Range<usize>, _, cx| {
                        range.map(|index| desk.item(index, cx)).collect::<Vec<_>>()
                    }),
                )
                .with_decoration(Rail(cx.weak_entity()))
                .track_scroll(&self.scroll)
                .flex_1()
                .min_h_0()
                .w_full(),
            );
        }
        let sep = || div().w(px(1.)).h(px(18.)).bg(rgb(0xd4dfe7));
        let selected = if v.explicit {
            format!(
                "{} {} {} {}   /   {}",
                l.t("Выбрано", "Selected"),
                v.count,
                l.t("из", "of"),
                v.zip.items.len(),
                bytes(v.size, l)
            )
        } else {
            format!(
                "{} {}   /   {}",
                l.t("Объектов", "Items"),
                v.count,
                bytes(v.size, l)
            )
        };
        let total = format!("{}   {}", v.zip.format, bytes(v.zip.packed, l));
        let file_warnings = if self.written.is_empty() {
            v.conflicts
        } else {
            v.conflicts.saturating_sub(self.written_files)
        };
        files.child(
            row()
                .h(px(49.))
                .px(px(16.))
                .border_t_1()
                .border_color(rgb(EDGE))
                .gap(px(14.))
                .flex_none()
                .bg(rgb(WASH))
                .child(icon("archive", 17., GREEN))
                .child(heavy(total, 12.5, SECOND))
                .child(sep())
                .child(label(selected, 13., INK).truncate())
                .when(v.zip.skipped > 0, |d| {
                    d.child(label(
                        format!("{} {}", l.t("Пропущено", "Skipped"), v.zip.skipped),
                        12.,
                        AMBER,
                    ))
                })
                .child(space())
                .when(
                    !v.explicit && file_warnings == 0 && v.zip.skipped == 0,
                    |d| {
                        d.child(
                            label(
                                l.t(
                                    "Перетащите файлы в папку или на рабочий стол",
                                    "Drag files to a folder or the desktop",
                                ),
                                12.5,
                                SECOND,
                            )
                            .truncate(),
                        )
                    },
                )
                .when(file_warnings > 0, |d| {
                    d.child(
                        button(
                            cx,
                            "conflicts",
                            &format!("{} {}", l.t("Совпадения", "Conflicts"), file_warnings),
                            "alert",
                            Cmd::Conflicts,
                            Tool,
                        )
                        .bg(rgb(0xffefd9)),
                    )
                })
                .child(
                    button(
                        cx,
                        "quick-extract",
                        l.t("Извлечь в папку", "Extract to"),
                        "extract",
                        Cmd::Start,
                        if v.count > 0 && !v.rows.is_empty() {
                            Primary
                        } else {
                            Off
                        },
                    )
                    .h(px(34.)),
                ),
        )
    }
    fn notice_bar(&self, n: &Notice, cx: &Context<Self>) -> Div {
        let l = self.lang;
        let (bg, fg, glyph, msg, folder) = match n {
            Notice::Error(s) => (0xffefec, 0x923926, "alert", s, false),
            Notice::Success(s, p) => (MINT, GREEN, "check", s, p.is_some()),
        };
        row()
            .w_full()
            .flex_none()
            .bg(rgb(bg))
            .gap(px(10.))
            .px(px(20.))
            .py(px(6.))
            .child(icon(glyph, 18., fg))
            .child(
                label(msg, 13., fg)
                    .flex_1()
                    .min_w_0()
                    .max_h(px(68.))
                    .overflow_hidden(),
            )
            .when(folder, |d| {
                d.child(button(
                    cx,
                    "reveal",
                    l.t("Открыть папку", "Open folder"),
                    "open",
                    Cmd::Reveal,
                    Ghost,
                ))
            })
            .child(button(cx, "dismiss-notice", "", "close", Cmd::Clear, Tool))
    }

    fn dialog(&self, m: Modal, cx: &Context<Self>) -> Div {
        let l = self.lang;
        let title = match m {
            Modal::Create => l.t("Создать ZIP", "Create ZIP"),
            Modal::Shell => l.t("Проводник Windows", "Windows Explorer"),
            Modal::Extract => l.t("Распаковка", "Extract files"),
            Modal::Password => l.t("Пароль ZIP", "ZIP password"),
            Modal::Replace => l.t("Заменить файлы?", "Replace files?"),
            Modal::Undo => l.t("Отменить распаковку?", "Undo extraction?"),
            Modal::Help => l.t("О программе", "About Zipturn"),
            Modal::Preview => l.t("Просмотр", "Preview"),
        };
        let mut panel = col()
            .w(px(428.))
            .p(px(25.))
            .bg(rgb(WHITE))
            .rounded(px(15.))
            .shadow_lg()
            .gap(px(16.))
            .child(
                row()
                    .justify_between()
                    .child(heavy(title, 20., INK))
                    .child(button(
                        cx,
                        "dismiss-dialog",
                        "",
                        "close",
                        Cmd::Dismiss,
                        Tool,
                    )),
            );
        match m {
            Modal::Shell => {
                panel=panel.w(px(469.)).child(row().gap(px(14.)).child(tool("shell",42.)).child(
                        label(l.t("Открывайте архивы прямо в Проводнике через меню «Открыть с помощью».","Choose Zipturn in the Open with menu in File Explorer."),14.,INK).flex_1()))
                    .child(label(l.t("Регистрация действует для текущей учётной записи. Оставьте Zipturn.exe в этой папке. Назначить программу по умолчанию можно в настройках Windows.","Registration applies to your Windows account. Keep Zipturn.exe in this folder. Choose your defaults in Windows Settings."),13.,SECOND))
                    .child(button(cx,"register",if self.registered{l.t("Убрать из меню","Remove from Open with")}else{l.t("Добавить в «Открыть с помощью»","Add to Open with")},"",Cmd::Register,if self.registered{Border}else{Primary}).w_full())
                    .child(button(cx,"defaults",l.t("Приложения по умолчанию","Default apps"),"open",Cmd::Defaults,Border).w_full());
            }
            Modal::Password => {
                let Some((path, wrong)) = &self.pending else {
                    return overlay(panel);
                };
                panel=panel.child(heavy(path.file_name().unwrap_or_default().to_string_lossy(),14.,INK).truncate())
                    .when(*wrong,|d|d.child(label(l.t("Пароль не подошёл. Попробуйте ещё раз.","Incorrect password. Try again."),13.,0xa43819)))
                    .child(row().w_full().h(px(43.)).gap(px(12.)).rounded(px(7.)).px(px(12.)).border_1().border_color(rgb(GREEN)).child(icon("lock",17.,GREEN))
                        .child(label(if self.password.is_empty(){l.t("Введите пароль","Enter password").to_string()}else{"*".repeat(self.password.chars().count())},15.,INK).flex_1().truncate()))
                    .child(label(l.t("Введите с клавиатуры или вставьте по Ctrl+V. Пароль остаётся в памяти, пока архив открыт.","Type or paste with Ctrl+V. The password stays in memory while this archive is open."),13.,SECOND))
                    .child(button(cx,"unlock",l.t("Открыть архив","Open archive"),"",Cmd::Password,if self.password.is_empty(){Off}else{Primary}));
            }
            Modal::Extract => {
                let Some(v) = &self.view else {
                    return overlay(panel);
                };
                let selected = format!(
                    "{} {}   /   {}",
                    l.t("Выбрано", "Selected"),
                    v.count,
                    bytes(v.size, l)
                );
                let root = v.plan.root.display().to_string();
                panel=panel.w(px(514.))
                    .child(row().gap(px(10.)).child(tool("extract",31.)).child(heavy(selected,14.,INK)).child(space())
                        .child(label(format!("{} {}",l.t("К записи","To write"),bytes(v.bytes_out(),l)),13.,SECOND)))
                    .child(line())
                    .child(heavy(l.t("Папка назначения","Destination folder"),14.,INK))
                    .child(row().gap(px(8.)).child(label(root.clone(),13.,INK).flex_1().min_w_0().bg(rgb(WASH)).p(px(9.)).rounded(px(6.)).whitespace_nowrap().overflow_hidden().text_ellipsis_start())
                        .child(button(cx,"choose",l.t("Обзор","Browse"),"open",Cmd::Choose,Border).h(px(36.))))
                    .when(v.conflict_count>0,|d|d
                        .child(button(cx,"see-existing",&format!("{} {}",l.t("Уже есть в папке","Existing files"),v.conflict_count),"alert",Cmd::Conflicts,Tool).justify_start().bg(rgb(0xffefd9)))
                        .child(row().id("replace").cursor_pointer().gap(px(9.)).role(Role::CheckBox).aria_label(l.t("Заменить существующие","Replace existing files"))
                            .aria_toggled(if v.replace{Toggled::True}else{Toggled::False})
                            .on_click(cx.listener(|d,_,w,cx|d.dispatch(Cmd::Replace,w,cx)))
                            .child(tick(v.replace,false)).child(label(l.t("Заменить существующие файлы","Replace existing files"),14.,INK))))
                    .child(label(if v.conflict_count>0&&!v.replace{l.t("Совпадения будут пропущены. Для новой копии выберите другую папку.","Files that already exist will be skipped. Choose another folder to keep both.")}else{l.t("Ctrl+Z отменяет распаковку до выхода из Zipturn.","Press Ctrl+Z to undo extraction before you quit Zipturn.")},13.,SECOND))
                    .child(row().gap(px(10.)).justify_end()
                        .child(button(cx,"cancel-extract",l.t("Отмена","Cancel"),"",Cmd::Dismiss,Border))
                        .child(button(cx,"extract",&format!("{} ({})",l.t("Извлечь","Extract"),v.will_write()),"extract",Cmd::Confirm,if v.will_write()>0{Primary}else{Off})));
            }

            Modal::Create => {
                panel=panel.child(label(l.t("Выберите содержимое архива, затем укажите имя нового ZIP.","Choose what to include, then name the new ZIP."),14.,SECOND))
                    .child(button(cx,"pick-files",l.t("Выбрать файлы","Select files"),"file",Cmd::AddFiles,Primary).w_full())
                    .child(button(cx,"pick-folder",l.t("Упаковать папку","Compress folder"),"folder",Cmd::AddFolder,Border).w_full())
                    .child(line())
                    .child(button(cx,"pick-project",l.t("Упаковать проект","Compress project"),"code",Cmd::Project,Border).w_full())
                    .child(label(l.t("Учитывает .gitignore и пропускает .git, .env, node_modules и папки сборки. Проверьте состав перед отправкой.","Uses .gitignore and skips .git, .env, node_modules and build folders. Review the ZIP before sharing."),13.,SECOND));
            }
            Modal::Preview => {
                let Some((id, content)) = &self.preview else {
                    return overlay(panel);
                };
                let item = &self.view.as_ref().unwrap().zip.items[*id];
                let info = format!("{}   /   {}", item.path, bytes(item.bytes, l));
                panel = panel.w(px(700.)).child(heavy(info, 14., INK).truncate());
                panel = match content {
                    Preview::Photo { png, width, height } => panel
                        .child(
                            img(std::sync::Arc::new(Image::from_bytes(
                                ImageFormat::Png,
                                png.clone(),
                            )))
                            .object_fit(ObjectFit::Contain)
                            .w_full()
                            .h(px(279.)),
                        )
                        .child(label(format!("{width} × {height} px"), 13., SECOND)),
                    Preview::Text(text) => panel.child(
                        col()
                            .id("text-preview")
                            .w_full()
                            .h(px(283.))
                            .overflow_y_scroll()
                            .bg(rgb(WASH))
                            .p(px(12.))
                            .rounded(px(6.))
                            .child(
                                label(text, 13., INK)
                                    .font_family("Consolas")
                                    .flex_none()
                                    .w_full(),
                            ),
                    ),
                    Preview::Info { crc, method } => panel
                        .child(label(
                            l.t(
                                "Для этого типа или размера файла доступен просмотр свойств.",
                                "Only compression details are available for this entry.",
                            ),
                            14.,
                            SECOND,
                        ))
                        .child(label(
                            crc.map_or_else(
                                || method.clone(),
                                |c| format!("{method}   /   CRC32 {c:08X}"),
                            ),
                            13.,
                            INK,
                        )),
                };
                if !item.folder {
                    let allowed = zipturn::features::can_open(std::path::Path::new(&item.path));
                    panel = panel.child(
                        row()
                            .gap(px(10.))
                            .justify_end()
                            .child(button(
                                cx,
                                "save",
                                l.t("Сохранить как", "Save as"),
                                "extract",
                                Cmd::Export(false),
                                Border,
                            ))
                            .when(allowed, |d| {
                                d.child(button(
                                    cx,
                                    "external",
                                    l.t("Сохранить и открыть", "Save and open"),
                                    "open",
                                    Cmd::Export(true),
                                    Primary,
                                ))
                            }),
                    );
                }
            }
            Modal::Help => {
                panel=panel.w(px(510.)).child(row().gap(px(10.)).child(art(true).size(px(34.))).child(heavy(concat!("Zipturn ",env!("CARGO_PKG_VERSION")),17.,INK)))
                    .child(heavy(l.t("Открытие и распаковка","Open and extract"),14.,INK))
                    .child(label("ZIP, RAR, RAR5, 7z, TAR, GZ, BZ2, XZ, ZST, CAB, ISO, LZMA, CPIO, LHA, XAR, AR, JAR, APK, EPUB, CBZ, CBR",14.,SECOND))
                    .child(label(l.t("Создание архивов и ввод пароля доступны для ZIP. Для остальных форматов используется системная библиотека Windows. Ссылки пропускаются.","Create ZIP files and open encrypted ZIPs. Other formats use the Windows archive library. Links are skipped."),13.,SECOND))
                    .child(line())
                    .child(label(l.t("Для копирования тяните строки в Проводник или нажмите Ctrl+C. Ctrl и Shift выделяют несколько строк. Ctrl+T проверяет архив. До выхода из Zipturn сочетание Ctrl+Z отменяет действие «Извлечь».","Drag files to Explorer or press Ctrl+C. Ctrl and Shift select multiple items. Ctrl+T tests the archive. Ctrl+Z undoes Extract until you quit."),13.,SECOND))
                    .child(label(l.t("Локальные диски, до 100 000 записей и 64 ГиБ.","Local drives only. Up to 100,000 entries and 64 GiB."),13.,SECOND));
            }
            Modal::Undo | Modal::Replace => {
                let (msg, path, verb) = if m == Modal::Undo {
                    let r = self.history.last().unwrap();
                    (
                        if l == zipturn::shared::Lang::Ru {
                            format!(
                                "Будет отменена запись файлов ({}) и восстановлены оригиналы ({}). Если файлы изменены, операция остановится.",
                                r.count, r.originals
                            )
                        } else {
                            format!(
                                "Undo {} file writes and restore {} originals. Changes to extracted files will stop this operation.",
                                r.count, r.originals
                            )
                        },
                        &r.path,
                        l.t("Вернуть как было", "Undo extraction"),
                    )
                } else {
                    let v = self.view.as_ref().unwrap();
                    (
                        if l == zipturn::shared::Lang::Ru {
                            format!(
                                "Заменить выбранные файлы ({})? Оригиналы можно вернуть до закрытия Zipturn.",
                                v.conflict_count
                            )
                        } else {
                            format!(
                                "Replace {} existing files. You can restore the originals until you quit Zipturn.",
                                v.conflict_count
                            )
                        },
                        &v.plan.root,
                        l.t("Заменить", "Replace"),
                    )
                };
                panel = panel
                    .child(label(msg, 14., SECOND))
                    .child(
                        label(path.display().to_string(), 13., INK)
                            .truncate()
                            .bg(rgb(WASH))
                            .p(px(10.))
                            .rounded(px(6.)),
                    )
                    .child(
                        row()
                            .justify_end()
                            .gap(px(10.))
                            .child(button(
                                cx,
                                "back",
                                l.t("Назад", "Back"),
                                "",
                                Cmd::Dismiss,
                                Border,
                            ))
                            .child(button(
                                cx,
                                "confirm",
                                verb,
                                if m == Modal::Undo { "undo" } else { "extract" },
                                Cmd::Confirm,
                                if m == Modal::Undo { Primary } else { Warn },
                            )),
                    );
            }
        }
        overlay(panel)
    }
}
fn overlay(panel: Div) -> Div {
    row()
        .absolute()
        .inset_0()
        .occlude()
        .bg(rgba(0x14293562))
        .justify_center()
        .child(panel)
}

impl Render for Desk {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.poll(win, cx);
        let mut base = col()
            .id("zipturn")
            .role(Role::Application)
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .bg(rgb(WHITE))
            .text_color(rgb(INK))
            .font_family("Segoe UI")
            .text_size(px(14.))
            .line_height(px(20.))
            .overflow_hidden()
            .on_mouse_move(cx.listener(|d, e: &gpui::MouseMoveEvent, _, cx| d.pointer_move(e, cx)))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|d, _, _, _| {
                    d.press = None;
                    d.scroll_drag = None;
                }),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|d, _, _, _| {
                    d.press = None;
                    d.scroll_drag = None;
                }),
            )
            .on_key_down(cx.listener(Self::keys))
            .on_drop(cx.listener(|d, paths: &ExternalPaths, w, cx| {
                d.drop_paths(paths.paths(), w);
                cx.notify();
            }))
            .drag_over::<ExternalPaths>(|s, _, _, _| s.border_2().border_color(rgb(GREEN)))
            .child(self.chrome(win, cx));
        if let Some(n) = &self.notice {
            base = base.child(self.notice_bar(n, cx));
        }
        base = base.child(if let Some(v) = &self.view {
            self.workspace(v, cx)
        } else {
            self.welcome(cx)
        });
        if let Some(t) = &self.task {
            let pct = t.job.percent();
            base = base.child(overlay(
                col()
                    .w(px(375.))
                    .rounded(px(14.))
                    .bg(rgb(WHITE))
                    .p(px(24.))
                    .shadow_lg()
                    .gap(px(18.))
                    .child(
                        row()
                            .justify_between()
                            .child(heavy(t.title, 17., INK))
                            .child(label(format!("{pct}%"), 14., GREEN)),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.))
                            .bg(rgb(EDGE))
                            .rounded(px(3.))
                            .overflow_hidden()
                            .child(div().h_full().bg(rgb(GREEN)).w(relative(pct as f32 / 100.))),
                    )
                    .child(button(
                        cx,
                        "cancel",
                        self.lang.t("Отменить", "Cancel"),
                        "",
                        Cmd::Cancel,
                        Border,
                    )),
            ));
        } else if let Some(m) = self.modal {
            base = base.child(self.dialog(m, cx));
        }
        base
    }
}
