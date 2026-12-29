//! Gives the program its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_manifest_file("res/smoothly.manifest").set("ProductName", "Smoothly").set("FileDescription", "Smoothly").set("OriginalFilename", "smoothly.exe").set("LegalCopyright", "GPL-3.0");
    if std::path::Path::new("res/smoothly.ico").exists() {
        r.set_icon("res/smoothly.ico");
    }
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no resources: {e}");
    }
}
