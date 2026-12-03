fn main() {
    #[cfg(windows)]
    {
        let configured_icon = "assets/icon.ico";
        let bundled_icon = "../../packaging/mine-kiwi-icon.ico";
        println!("cargo:rerun-if-changed={configured_icon}");
        println!("cargo:rerun-if-changed={bundled_icon}");
        let icon = if std::path::Path::new(configured_icon).is_file() {
            configured_icon
        } else {
            bundled_icon
        };
        let mut res = winres::WindowsResource::new();
        res.set_icon(icon);
        res.compile()
            .expect("failed to embed Windows launcher icon");
    }
}
