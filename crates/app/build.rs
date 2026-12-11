//! Windows only: nhúng icon (resource id 1, cửa sổ GPUI nạp id này) và khối version vào
//! `rainglass.exe`. Build script chạy trên máy host nên đọc target OS từ biến Cargo.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/rainglass.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("assets/icon/rainglass.ico", "1");
        res.set("ProductName", "Rainglass");
        res.set("FileDescription", "Rainglass");
        res.set("LegalCopyright", "MIT License");
        if let Err(e) = res.compile() {
            println!("cargo:warning=cannot embed Windows resources: {e}");
        }
    }
}
