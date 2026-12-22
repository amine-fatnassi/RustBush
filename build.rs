fn main() {
    println!("cargo:rerun-if-changed=assets/rustbush.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon_with_id("assets/rustbush.ico", "1");
    if let Err(e) = r.compile() {
        println!("cargo:warning=no exe icon: {e}");
    }
}
