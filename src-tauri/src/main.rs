// Prevents additional console window on Windows in release GUI mode, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
extern "system" {
    fn AttachConsole(dwProcessId: u32) -> i32;
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        if args[1] == "--gui-optimize" {
            let paths: Vec<String> = args.into_iter().skip(2).collect();
            rustpix_lib::run_with_startup_paths(paths);
            return;
        }
        #[cfg(windows)]
        unsafe {
            // Attach to parent console so CLI stdout/stderr display in PowerShell/CMD in release builds
            AttachConsole(0xFFFF_FFFF);
        }
        std::process::exit(rustpix_lib::cli::run_cli());
    }

    rustpix_lib::run()
}
