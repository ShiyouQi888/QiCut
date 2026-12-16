#![deny(unsafe_op_in_unsafe_fn)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
#[path = "QiCutWindow.rs"]
mod qicut_window;

#[cfg(target_os = "windows")]
fn main() {
    let manifest = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    if let Err(error) = qicut_window::qicut_run(manifest) {
        eprintln!("QiCut desktop could not start: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("This QiCut desktop build currently targets native Windows UI.");
    std::process::exit(2);
}
