use crate::ui::ui_len;
use gpui_kit::component::{ActiveTheme, Sizable as _, h_flex, spinner::Spinner, v_flex};
use gpui_kit::{App, IntoElement, Role, div, prelude::*, relative};
use launcher_bridge::{InstanceTaskView, ProgressUnit};

pub fn format_progress(current: u64, total: u64, unit: ProgressUnit) -> String {
    let current = current.min(total);
    match unit {
        ProgressUnit::Bytes => {
            let mb_current = current as f32 / (1024.0 * 1024.0);
            let mb_total = total as f32 / (1024.0 * 1024.0);
            format!("{mb_current:.1} / {mb_total:.1} MB")
        }
        ProgressUnit::Items => format!("{current}/{total}"),
    }
}

fn task_fraction(task: &InstanceTaskView) -> f32 {
    if task.total == 0 {
        return 0.0;
    }
    (task.current as f32 / task.total as f32).clamp(0.0, 1.0)
}

fn task_row(task: &InstanceTaskView, cx: &App) -> impl IntoElement {
    let color = cx.theme().muted;
    let radius = cx.theme().radius;

    let row = v_flex()
        .id(("installation-progress", task.id))
        .role(Role::Status)
        .aria_label(task.message.to_string())
        .w_full()
        .rounded(radius)
        .border_1()
        .border_color(color)
        .px_2()
        .py_1()
        .gap_1()
        .text_xs();

    if task.total == 0 {
        return row.child(
            h_flex()
                .items_center()
                .gap_2()
                .child(Spinner::new().xsmall())
                .child(div().min_w_0().flex_1().child(task.message.to_string())),
        );
    }

    row.child(
        h_flex()
            .gap_2()
            .items_start()
            .child(div().min_w_0().flex_1().child(task.message.to_string()))
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(cx.theme().muted_foreground)
                    .child(format_progress(task.current, task.total, task.unit)),
            ),
    )
    .child(
        div()
            .h(ui_len(3.0))
            .w_full()
            .rounded_full()
            .bg(color)
            .child(
                div()
                    .h_full()
                    .w(relative(task_fraction(task)))
                    .rounded_full()
                    .bg(cx.theme().primary),
            ),
    )
}

pub fn task_progress_rows(tasks: &[InstanceTaskView], cx: &App) -> gpui_kit::Div {
    v_flex().w_full().gap_1().children(
        tasks
            .iter()
            .filter(|task| !task.finished)
            .map(|task| task_row(task, cx)),
    )
}
