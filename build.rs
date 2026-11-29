fn main() {
    slint_build::compile("ui/cabinet.slint").expect("compilar interface Slint");
    println!("cargo:rerun-if-changed=src/video.c");
    if matches!(
        std::env::var("CARGO_CFG_TARGET_OS").as_deref(),
        Ok("linux" | "macos")
    ) {
        let mpv = pkg_config::Config::new()
            .probe("mpv")
            .expect("instale libmpv-dev no Linux ou mpv via Homebrew no macOS");
        cc::Build::new()
            .file("src/video.c")
            .includes(mpv.include_paths)
            .compile("palco_video");
    }
}
