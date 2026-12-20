use gtk::{glib, prelude::GtkSettingsExt};
use std::{env, fs, io};

pub fn init() {
    // Match the same desktop entry even when the release filename contains a version.
    glib::set_prgname(Some("CourSys"));
    glib::set_application_name("CourSys");
}

pub fn title_icon() {
    gtk::Window::set_default_icon(&crate::icon::linux_icon());
    // Preserve the user's arrangement of minimize, maximize and close buttons.
    if let Some(settings) = gtk::Settings::default()
        && let Some(layout) = settings.gtk_decoration_layout()
        && !layout.contains("icon")
    {
        let layout = if layout.contains("menu") {
            layout.replace("menu", "icon")
        } else if layout.starts_with(':') {
            format!("icon{layout}")
        } else {
            format!("icon,{layout}")
        };
        settings.set_gtk_decoration_layout(Some(&layout));
    }
}

// Wayland launchers look up the icon by desktop ID. Installing a launcher is
// opt-in and never writes files alongside the portable executable.
pub fn install() -> io::Result<()> {
    let exe = env::current_exe()?;
    let exe = exe
        .to_str()
        .ok_or_else(|| io::Error::other("程序路径需为 UTF-8"))?;
    let data = dirs::data_dir().ok_or_else(|| io::Error::other("未找到用户数据目录"))?;
    let apps = data.join("applications");
    let icons = data.join("icons/hicolor/scalable/apps");
    fs::create_dir_all(&apps)?;
    fs::create_dir_all(&icons)?;
    let mut command = String::from("\"");
    for c in exe.chars() {
        if matches!(c, '"' | '$' | '`' | '\\') {
            command.push('\\');
        } else if c == '%' {
            command.push('%');
        }
        command.push(c);
    }
    command.push('"');
    let file = glib::KeyFile::new();
    for (key, value) in [
        ("Type", "Application"),
        ("Name", "CourSys"),
        ("Exec", command.as_str()),
        ("Icon", "CourSys"),
        ("StartupWMClass", "CourSys"),
        ("Categories", "Education;"),
    ] {
        file.set_string("Desktop Entry", key, value);
    }
    fs::write(
        icons.join("CourSys.svg"),
        include_bytes!("../../frontend/public/mark.svg"),
    )?;
    fs::write(apps.join("CourSys.desktop"), file.to_data().as_bytes())
}
