use tao::window::Window;

#[cfg(target_os = "linux")]
pub fn linux_icon() -> gtk::gdk_pixbuf::Pixbuf {
    use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
    // Embedded pixels do not require an image loader or a running D-Bus service.
    let pixels: &[u8; 128 * 128 * 4] = include_bytes!("../resources/icon.rgba");
    Pixbuf::from_bytes(
        &gtk::glib::Bytes::from_static(pixels),
        Colorspace::Rgb,
        true,
        8,
        128,
        128,
        128 * 4,
    )
}

#[cfg(target_os = "linux")]
pub fn apply(window: &Window) {
    use gtk::prelude::GtkWindowExt;
    use tao::platform::unix::WindowExtUnix;

    let icon = linux_icon();

    window.gtk_window().set_icon(Some(&icon));
    debug_assert!(window.gtk_window().icon().is_some());
}

#[cfg(windows)]
pub fn apply(window: &Window) {
    use tao::dpi::PhysicalSize;
    use tao::platform::windows::{IconExtWindows, WindowExtWindows};
    use tao::window::Icon;

    let icon = |size| Icon::from_resource(1, Some(PhysicalSize::new(size, size))).ok();
    window.set_window_icon(icon(32));
    window.set_taskbar_icon(icon(64));
}

#[cfg(target_os = "macos")]
pub fn apply(_: &Window) {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let app = NSApplication::sharedApplication(MainThreadMarker::new().expect("UI thread"));
    let image = NSImage::initWithData(
        NSImage::alloc(),
        &NSData::with_bytes(include_bytes!("../resources/icon.png")),
    )
    .expect("embedded icon");
    // SAFETY: AppKit receives a non-nil image on the main thread.
    unsafe { app.setApplicationIconImage(Some(&image)) };
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn embedded_icon_decodes_with_alpha() {
    let icon = linux_icon();
    assert_eq!((icon.width(), icon.height()), (128, 128));
    assert!(icon.has_alpha());
    let pixels = icon.read_pixel_bytes();
    assert_eq!(pixels[3], 0);
    assert!(pixels.as_chunks::<4>().0.contains(&[237, 108, 0, 255]));
}
