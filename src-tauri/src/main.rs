// Prevents additional console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Run by ssh for a password or a question: answered through the running app, no window.
    if let Some(code) = oculus_gui_lib::answer_ssh() {
        std::process::exit(code);
    }
    // Or `kairo list` and `kairo run`, answered in there before anything opens.
    oculus_gui_lib::run()
}
