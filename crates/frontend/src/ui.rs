use gpui_kit::component::Theme;
use gpui_kit::{
    App, AppContext, Context, Entity, IntoElement, Pixels, Rems, Render, Window, px, rems,
};

use crate::{entity::DataEntities, pages::instances::InstancesPage};

pub(crate) const BASE_WIDTH: f32 = 402.0;
pub(crate) const BASE_HEIGHT: f32 = 434.0;
const BASE_FONT_SIZE: f32 = 16.0;

pub(crate) fn update_scale(window: &mut Window, cx: &mut App) {
    let viewport = window.viewport_size();
    let scale = (viewport.width.as_f32() / BASE_WIDTH)
        .min(viewport.height.as_f32() / BASE_HEIGHT)
        .clamp(0.9, 3.0);
    let font_size = px(BASE_FONT_SIZE * scale);
    if window.rem_size() != font_size {
        let theme = Theme::global_mut(cx);
        theme.font_size = font_size;
        theme.mono_font_size = px(13.0 * scale);
        window.set_rem_size(font_size);
        window.refresh();
    }
}

pub(crate) fn ui_len(base_pixels: f32) -> Rems {
    rems(base_pixels / BASE_FONT_SIZE)
}

pub(crate) fn dialog_width(window: &Window, base_pixels: f32) -> Pixels {
    ui_len(base_pixels)
        .to_pixels(window.rem_size())
        .min(window.viewport_size().width - ui_len(16.0).to_pixels(window.rem_size()))
}

pub struct LauncherUI {
    instances_page: Entity<InstancesPage>,
}

impl LauncherUI {
    pub fn new(data: &DataEntities, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            instances_page: cx.new(|cx| InstancesPage::new(data, window, cx)),
        }
    }
}

impl Render for LauncherUI {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.instances_page.clone()
    }
}
