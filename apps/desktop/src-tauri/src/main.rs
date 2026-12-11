//! Native executable entry point delegating to the Charon desktop library.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    charon_desktop_lib::run();
}
