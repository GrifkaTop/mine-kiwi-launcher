use std::{fs, path::Path};

use gpui_kit::{App, Bounds, Window, WindowBounds, px, size};
use serde::{Deserialize, Serialize};

use crate::ui::{BASE_HEIGHT, BASE_WIDTH};

pub(crate) const MIN_WIDTH: f32 = 380.0;
pub(crate) const MIN_HEIGHT: f32 = 410.0;

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
pub(crate) struct WindowSize {
    width: f32,
    height: f32,
    maximized: bool,
}

impl Default for WindowSize {
    fn default() -> Self {
        Self {
            width: 2.0 * BASE_WIDTH,
            height: 2.0 * BASE_HEIGHT,
            maximized: false,
        }
    }
}

impl WindowSize {
    pub(crate) fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub(crate) fn read(window: &Window) -> Self {
        let bounds = window.window_bounds();
        let size = bounds.get_bounds().size;
        Self {
            width: size.width.as_f32().max(MIN_WIDTH),
            height: size.height.as_f32().max(MIN_HEIGHT),
            maximized: matches!(bounds, WindowBounds::Maximized(_)),
        }
    }

    pub(crate) fn initial_bounds(self, cx: &App) -> WindowBounds {
        let mut width = self.width.max(MIN_WIDTH);
        let mut height = self.height.max(MIN_HEIGHT);
        if let Some(display) = cx.primary_display() {
            let display_size = display.visible_bounds().size;
            width = width.min((display_size.width.as_f32() - 32.0).max(MIN_WIDTH));
            height = height.min((display_size.height.as_f32() - 32.0).max(MIN_HEIGHT));
        }
        let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
        if self.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        }
    }

    pub(crate) fn save(self, path: &Path) -> anyhow::Result<()> {
        let parent = path
            .parent()
            .expect("window state is under the launcher profile");
        fs::create_dir_all(parent)?;
        let temp = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(temp.as_file(), &self)?;
        temp.persist(path)?;
        Ok(())
    }
}
