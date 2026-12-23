pub mod backend;
pub mod core_mods;

pub mod physics;
pub mod axis;
pub mod bitvec;
pub mod eq_float;
pub mod num_traits;

fn main() {
    match backend::init() {
        Ok(_) => {},
        Err(err) => eprintln!("Application exited with error {err}"),
    }
}
