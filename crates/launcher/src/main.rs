#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use std::path::PathBuf;

use launcher_build_config::data_dir_name;
use log::LevelFilter;
use utils::logging::setup_logger;

fn main() -> anyhow::Result<()> {
    let profile_dir = profile_dir();
    let launcher_dir =
        std::fs::read_to_string(profile_dir.join(launcher_backend::CONTENT_LOCATION))
            .ok()
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| profile_dir.clone());
    let install_on_open = std::env::args_os().any(|arg| arg == "--install-mine-kiwi");
    setup_logger(
        &launcher_dir.join("logs").join("launcher.log"),
        true,
        LevelFilter::Info,
    )?;

    let runtime = tokio::runtime::Runtime::new()?;

    let (backend_sender, backend_receiver, frontend_sender, frontend_receiver) =
        launcher_bridge::channel();

    let backend_dir = launcher_dir.clone();
    let window_state_path = profile_dir.join("window.json");
    runtime.spawn(async move {
        if let Err(err) = launcher_backend::run(
            backend_dir,
            profile_dir,
            install_on_open,
            backend_receiver,
            frontend_sender,
        )
        .await
        {
            log::error!("Launcher backend stopped with an error: {err:?}");
        }
    });

    launcher_frontend::start(
        launcher_dir,
        window_state_path,
        backend_sender,
        frontend_receiver,
    )
}

fn profile_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("POTATO_LAUNCHER_DATA_DIR").filter(|dir| !dir.is_empty()) {
        return PathBuf::from(dir);
    }
    dirs::data_dir()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        .join(data_dir_name())
}
