//! Gives the programs their icon and their name in Task Manager.
fn main() {
    println!("cargo:rerun-if-changed=assets/bubble-bar.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/bubble-bar.ico").set("FileDescription", "Bubble Bar").set("ProductName", "Bubble Bar").set("LegalCopyright", "MIT licence");
    // this needs Microsoft's resource compiler; without it the programs work the same
    if let Err(e) = r.compile() { println!("cargo:warning=no icon: {e}") }
}
