use std::sync::{Arc, OnceLock};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
};
use gpui_kit::{
    ImageSource, RenderImage, Role, Window, WindowControlArea, div, img, prelude::*, rgb,
};

use crate::ui::ui_len;

fn brand_icon() -> Option<Arc<RenderImage>> {
    static ICON: OnceLock<Option<Arc<RenderImage>>> = OnceLock::new();
    ICON.get_or_init(|| {
        let mut pixels =
            image::load_from_memory(include_bytes!("../../../../packaging/mine-kiwi-icon.png"))
                .ok()?
                .to_rgba8();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Some(Arc::new(RenderImage::new(smallvec::smallvec![
            image::Frame::new(pixels)
        ])))
    })
    .clone()
}

pub(crate) fn window_bar(back: Option<Button>, window: &Window) -> gpui_kit::Div {
    let maximized = window.is_maximized();
    let zoom_label = if maximized {
        "Восстановить размер"
    } else {
        "Развернуть"
    };
    let zoom_icon = if maximized {
        IconName::WindowRestore
    } else {
        IconName::WindowMaximize
    };
    let title = h_flex()
        .flex_1()
        .h_full()
        .items_center()
        .px_2()
        .gap_2()
        .text_sm()
        .children(brand_icon().map(|icon| img(ImageSource::Render(icon)).size(ui_len(23.0))))
        .child("Mine Kiwi");
    #[cfg(target_os = "windows")]
    let title = title.window_control_area(WindowControlArea::Drag);

    h_flex()
        .w_full()
        .h(ui_len(42.0))
        .flex_shrink_0()
        .items_center()
        .pl_2()
        .pr_1()
        .gap_1()
        .bg(rgb(0x18272b))
        .border_b_1()
        .border_color(rgb(0x344c50))
        .children(back)
        .child(title)
        .when(cfg!(target_os = "windows"), |bar| {
            bar.child(
                Button::new("launcher-window-minimize")
                    .accessibility_label("Свернуть")
                    .small()
                    .ghost()
                    .icon(IconName::Minus)
                    .on_click(|_, window, _| window.minimize_window()),
            )
            .child(
                div()
                    .id("launcher-window-zoom")
                    .role(Role::Button)
                    .aria_label(zoom_label)
                    .window_control_area(WindowControlArea::Max)
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(ui_len(28.0))
                    .rounded_sm()
                    .hover(|style| style.bg(rgb(0x304346)))
                    .child(gpui_kit::component::Icon::new(zoom_icon).small()),
            )
            .child(
                Button::new("launcher-window-close")
                    .accessibility_label("Закрыть лаунчер")
                    .small()
                    .ghost()
                    .icon(IconName::X)
                    .on_click(|_, _, cx| cx.quit()),
            )
        })
}
