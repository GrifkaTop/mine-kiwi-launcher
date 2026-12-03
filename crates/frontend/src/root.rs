use std::{future, path::PathBuf, time::Duration};

use gpui_kit::component::v_flex;
use gpui_kit::{
    AppContext, Context, IntoElement, ParentElement, Render, Styled, Task, Window, div,
};

use crate::{
    component::{notifications::notification_layer, window_bar::window_bar},
    entity::DataEntities,
    pages::update::UpdatePage,
    ui::{LauncherUI, update_scale},
    window_state::WindowSize,
};

pub struct LauncherRoot {
    ui: gpui_kit::Entity<LauncherUI>,
    update_page: gpui_kit::Entity<UpdatePage>,
    update: gpui_kit::Entity<crate::entity::update::UpdateEntries>,
    notifications: gpui_kit::Entity<crate::entity::notification::NotificationEntries>,
    window_state_path: PathBuf,
    window_size: WindowSize,
    window_size_dirty: bool,
    save_window_size: Option<Task<()>>,
    _update_subscription: gpui_kit::Subscription,
    _notifications_subscription: gpui_kit::Subscription,
    _resize_subscription: gpui_kit::Subscription,
    _quit_subscription: gpui_kit::Subscription,
}

impl LauncherRoot {
    pub fn new(
        data: &DataEntities,
        window_state_path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        update_scale(window, cx);
        let _resize_subscription = cx.observe_window_bounds(window, |root, window, cx| {
            update_scale(window, cx);
            root.remember_window_size(window, cx);
        });
        let _quit_subscription = cx.on_app_quit(|root, _| {
            root.flush_window_size();
            future::ready(())
        });
        let ui = cx.new(|cx| LauncherUI::new(data, window, cx));
        let update_page = cx.new(|_| UpdatePage::new(data));
        let update = data.update.clone();
        let notifications = data.notifications.clone();
        let _update_subscription = cx.subscribe(
            &update,
            |_, _, _: &crate::entity::update::UpdateStateChangedEvent, cx| cx.notify(),
        );
        let _notifications_subscription = cx.subscribe(
            &notifications,
            |_, _, _: &crate::entity::notification::NotificationsUpdatedEvent, cx| cx.notify(),
        );
        Self {
            ui,
            update_page,
            update,
            notifications,
            window_state_path,
            window_size: WindowSize::read(window),
            window_size_dirty: false,
            save_window_size: None,
            _update_subscription,
            _notifications_subscription,
            _resize_subscription,
            _quit_subscription,
        }
    }

    fn remember_window_size(&mut self, window: &Window, cx: &mut Context<Self>) {
        let size = WindowSize::read(window);
        if size == self.window_size {
            return;
        }
        self.window_size = size;
        self.window_size_dirty = true;
        self.save_window_size = Some(cx.spawn(async |root, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let _ = root.update(cx, |root, _| root.flush_window_size());
        }));
    }

    fn flush_window_size(&mut self) {
        if self.window_size_dirty {
            match self.window_size.save(&self.window_state_path) {
                Ok(()) => self.window_size_dirty = false,
                Err(error) => log::warn!("Failed to save launcher window size: {error:#}"),
            }
        }
    }
}

impl Render for LauncherRoot {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_updating = self.update.read(cx).is_blocking();
        let content: gpui_kit::AnyElement = if is_updating {
            v_flex()
                .size_full()
                .child(window_bar(None, window))
                .child(div().flex_1().min_h_0().child(self.update_page.clone()))
                .into_any_element()
        } else {
            v_flex()
                .size_full()
                .child(self.ui.clone())
                .into_any_element()
        };

        div()
            .relative()
            .size_full()
            .child(content)
            .child(notification_layer(self.notifications.clone(), cx))
    }
}
