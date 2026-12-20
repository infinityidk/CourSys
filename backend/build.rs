fn main() {
    println!("cargo:rerun-if-changed=resources/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("resources/icon.ico")
            .set("ProductName", "CourSys")
            .set("FileDescription", "CourSys")
            .compile()
            .expect("embed CourSys icon");
    }
}
