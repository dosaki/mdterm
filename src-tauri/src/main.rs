// Keeps every Windows build from opening a console window, the debug build
// in a pull request's test installer too, so it behaves as the release does.
#![windows_subsystem = "windows"]

fn main() {
    mdterm_lib::run()
}
