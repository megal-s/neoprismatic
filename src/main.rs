pub mod backend;
pub mod core_mods;

fn main() {
    match backend::init() {
        Ok(_) => {},
        Err(err) => eprintln!("Application exited with error {err}"),
    }
}
