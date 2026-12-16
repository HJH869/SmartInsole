fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&["get_snapshot", "save_settings"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("无法构建 Smartsole 的桌面清单");
}
