fn main() {
    println!("cargo:rerun-if-changed=app.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("app.ico")
        .set("ProductName", "RustyVision")
        .set("FileDescription", "RustyVision")
        .compile()
        .expect("could not embed the app icon");
}
