//! Puts the icon in the Windows program. The window loads the one with id 1.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        let icon = "assets/icon/claude-ui.ico";
        println!("cargo:rerun-if-changed={icon}");
        winresource::WindowsResource::new()
            .set_icon_with_id(icon, "1")
            .compile()
            .expect("cannot add the icon");
    }
}
