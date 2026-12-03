mod assets;
pub mod auth_qr;
pub mod component;
pub mod entity;
pub mod notification_text;
pub mod pages;
pub mod processor;
pub mod root;
pub mod ui;
mod window_state;

use std::path::PathBuf;

use entity::{
    DataEntities, account::AccountEntries, auth::AuthSession, backend::BackendList,
    instance::InstanceEntries, java_resolve::JavaResolveCache, local_create::LocalCreateEntries,
    notification::NotificationEntries, settings::LauncherSettingsEntries, update::UpdateEntries,
};
use gpui_kit::{App, AppContext, KeyBinding, TitlebarOptions, WindowOptions, actions, px, size};
use launcher_bridge::{BackendSender, FrontendReceiver};
use launcher_build_config::{launcher_app_id, launcher_name};
use processor::Processor;
use root::LauncherRoot;
use window_state::{MIN_HEIGHT, MIN_WIDTH, WindowSize};

actions!(
    launcher,
    [Quit, OpenPalette, OpenSettings, RefreshAll, GoBack]
);

pub fn launch_log_path(launcher_dir: &std::path::Path, dir_name: &str) -> PathBuf {
    launcher_dir
        .join("logs")
        .join(format!("launch-{dir_name}.log"))
}

pub fn game_dir(launcher_dir: &std::path::Path, dir_name: &str) -> PathBuf {
    launcher_dir
        .join("instances")
        .join(dir_name)
        .join("minecraft")
}

pub fn start(
    launcher_dir: PathBuf,
    window_state_path: PathBuf,
    backend_sender: BackendSender,
    mut receiver: FrontendReceiver,
) -> anyhow::Result<()> {
    gpui_kit::application()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
            let theme = gpui_kit::component::Theme::global_mut(cx);
            theme.overlay = gpui_kit::black().opacity(0.55);
            theme.popover = theme.tab_bar;
            theme.primary = gpui_kit::rgb(0xc4e47e).into();
            theme.primary_foreground = gpui_kit::rgb(0x182713).into();
            theme.button_primary = theme.primary;
            theme.button_primary_foreground = theme.primary_foreground;
            theme.button_primary_hover = gpui_kit::rgb(0xd6ee98).into();
            theme.button_primary_active = gpui_kit::rgb(0xaccd62).into();
            cx.bind_keys([
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-q", Quit, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("alt-f4", Quit, None),
                KeyBinding::new("escape", GoBack, Some("Launcher")),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-k", OpenPalette, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-,", OpenSettings, Some("Launcher")),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-r", RefreshAll, Some("Launcher")),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-k", OpenPalette, None),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-,", OpenSettings, Some("Launcher")),
                #[cfg(not(target_os = "macos"))]
                KeyBinding::new("ctrl-r", RefreshAll, Some("Launcher")),
            ]);
            cx.on_action(|_: &Quit, cx: &mut App| {
                cx.quit();
            });

            let instances = cx.new(|_| InstanceEntries::default());
            let backends = cx.new(|_| BackendList::default());
            let accounts = cx.new(|_| AccountEntries::default());
            let auth = cx.new(|_| AuthSession::default());
            let notifications = cx.new(|_| NotificationEntries::default());
            let settings = cx.new(|_| LauncherSettingsEntries::default());
            let local_create = cx.new(|_| LocalCreateEntries::default());
            let update = cx.new(|_| UpdateEntries::default());
            let java_resolve = cx.new(|_| JavaResolveCache::default());
            let data = DataEntities {
                instances,
                backends,
                accounts,
                auth,
                notifications,
                settings,
                local_create,
                update,
                java_resolve,
                backend_sender,
                launcher_dir,
            };

            let window_data = data.clone();
            let window_bounds = WindowSize::load(&window_state_path).initial_bounds(cx);
            gpui_kit::open_window(
                WindowOptions {
                    app_id: Some(launcher_app_id().into()),
                    titlebar: Some(TitlebarOptions {
                        title: Some(launcher_name().into()),
                        appears_transparent: cfg!(target_os = "windows"),
                        ..Default::default()
                    }),
                    window_bounds: Some(window_bounds),
                    window_min_size: Some(size(px(MIN_WIDTH), px(MIN_HEIGHT))),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    cx.new(|cx| LauncherRoot::new(&window_data, window_state_path, window, cx))
                },
            )
            .expect("failed to open main window");
            cx.activate(true);

            let mut processor = Processor::new(data);
            while let Some(message) = receiver.try_recv() {
                processor.process(message, cx);
            }

            cx.spawn(async move |cx| {
                while let Some(message) = receiver.recv().await {
                    cx.update(|cx| processor.process(message, cx));
                }
            })
            .detach();
        });

    Ok(())
}
