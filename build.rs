fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/github.ico");
        if std::path::Path::new("assets/github.ico").exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/github.ico");
            if let Err(e) = res.compile() {
                println!("cargo:warning=嵌入图标失败：{e}");
            }
        }
    }
}
