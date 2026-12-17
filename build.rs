fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "termshare");
        res.set("FileDescription", "termshare - shared SSH terminal for humans and AI");
        res.set("CompanyName", "termshare");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed icon/version resources: {e}");
        }
    }
}
