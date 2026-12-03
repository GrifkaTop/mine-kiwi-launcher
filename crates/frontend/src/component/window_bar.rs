use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
};
use gpui_kit::{WindowControlArea, prelude::*, px, rgb};

pub(crate) fn window_bar(back: Option<Button>) -> gpui_kit::Div {
    let title = h_flex()
        .flex_1()
        .h_full()
        .items_center()
        .px_2()
        .text_sm()
        .child("Mine Kiwi");
    #[cfg(target_os = "windows")]
    let title = title.window_control_area(WindowControlArea::Drag);

    h_flex()
        .w_full()
        .h(px(42.0))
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
                Button::new("launcher-window-close")
                    .accessibility_label("Закрыть лаунчер")
                    .small()
                    .ghost()
                    .icon(IconName::X)
                    .on_click(|_, _, cx| cx.quit()),
            )
        })
}
