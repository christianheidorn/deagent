fn main() {
    // Only these commands are available to the window.
    const COMMANDS: &[&str] = &[
        "scan",
        "reset",
        "running",
        "backups",
        "restore",
        "delete_backup",
        "show_in_finder",
        "open_link",
        "open_full_disk_access",
        "open_page",
        "about",
        "settings",
        "save_settings",
        "backups_size",
        "show_backups",
    ];
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).expect("The Tauri build failed");
}
