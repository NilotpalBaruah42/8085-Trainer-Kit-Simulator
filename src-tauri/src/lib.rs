//! 8085 Trainer Kit Simulator — Rust backend and Tauri 2 entry point.

pub mod assembler;
pub mod commands;
pub mod cpu;
pub mod exam;
pub mod session;
pub mod state;
pub mod trainer;

use std::sync::Mutex;

use state::AppSession;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Mutex::new(AppSession::new()))
        .invoke_handler(tauri::generate_handler![
            commands::init_app,
            commands::get_state,
            commands::ping,
            commands::press_key,
            commands::set_shift,
            commands::set_memory_base,
            commands::panel_action,
            commands::exam_start,
            commands::exam_goto,
            commands::exam_submit,
            commands::exam_status,
            commands::exam_exit,
            commands::dispatch,
            commands::get_examples,
        ])
        .run(tauri::generate_context!())
        .expect("error while running 8085 Trainer Kit Simulator");
}
