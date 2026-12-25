//! Puts the logo and the app's name into the exe.
fn main() {
    println!("cargo:rerun-if-changed=assets/logo.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon_with_id("assets/logo.ico", "1")
        .set("ProductName", "Trip planner")
        .set("FileDescription", "Trip planner")
        .compile()
        .expect("the logo could not be added");
}
