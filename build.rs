fn main() {
    // Icon resource #1: gpui loads it for the window class, so it's the taskbar and title bar
    // icon; Explorer and shortcuts use it too.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for("assets/app/icon.rc", ["f75-studio"], embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
