// Prevents additional console window on Windows in release GUI mode, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
extern "system" {
    fn AttachConsole(dwProcessId: u32) -> i32;
}

fn main() {
    if std::env::args_os().len() > 1 {
        #[cfg(windows)]
        unsafe {
            // Attach to parent console so CLI stdout/stderr display in PowerShell/CMD in release builds
            AttachConsole(0xFFFF_FFFF);
        }
        std::process::exit(rustpix_lib::cli::run_cli());
    }

    rustpix_lib::run()
}
