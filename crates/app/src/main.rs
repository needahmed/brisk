//! Brisk: a file explorer that is there at once.
#![windows_subsystem = "windows"]
mod app;
mod batch;
mod bench;
mod grid;
mod jobs;
mod menu;
mod panes;
mod shot;
mod sizes;
mod tab;
#[cfg(test)]
mod tests;
mod tree;
mod view;
mod win;

use windows::core::{w, HSTRING};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    unsafe {
        // So that words reach the terminal it was started from.
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let soft = args.iter().any(|a| a == "--soft");
    match args.first().map(String::as_str) {
        Some("--version") => println!("Brisk {}", env!("CARGO_PKG_VERSION")),
        Some("--shot") => shot::run(&args[1..]),
        Some("--bench") => bench::run(&args[1..]),
        // Also the way out if the window does not open.
        Some("--default") => {
            let r = match args.get(1).map(String::as_str) {
                Some("on") => brisk_platform::usual::set(true),
                Some("off") => brisk_platform::usual::set(false),
                _ => Ok(()),
            };
            match r {
                Ok(()) => println!("Folders open in {}", if brisk_platform::usual::on() { "Brisk" } else { "File Explorer" }),
                Err(e) => eprintln!("{e}"),
            }
        }
        _ => {
            let here = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
            let start = args.iter().find(|a| !a.starts_with("--")).map(|a| brisk_core::path::typed(a, &here, |v| std::env::var(v).ok()));
            if let Err(e) = win::run(start, soft) {
                unsafe {
                    MessageBoxW(None, &HSTRING::from(e.message()), w!("Brisk"), MB_ICONERROR);
                }
            }
        }
    }
}
