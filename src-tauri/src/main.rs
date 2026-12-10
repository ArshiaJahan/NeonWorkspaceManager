// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // `neonws <command>` → CLI / MCP server instead of the window
    if args.len() > 1 && !args[1].starts_with("--autostart") {
        #[cfg(windows)]
        if args[1] != "mcp" {
            // GUI-subsystem exe: attach to the calling terminal so CLI output is visible
            unsafe {
                windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS);
            }
        }
        if let Some(code) = neonworkspacemanager_lib::cli::run(&args) {
            std::process::exit(code);
        }
    }
    neonworkspacemanager_lib::run()
}
