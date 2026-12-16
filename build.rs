fn main() {
    #[cfg(all(windows, feature = "desktop"))]
    {
        println!("cargo:rerun-if-changed=assets/tagtime.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/tagtime.ico")
            .set("ProductName", "Tagtime")
            .set("FileDescription", "Tagtime")
            .compile()
            .expect("compile Windows icon resources");
    }
}
