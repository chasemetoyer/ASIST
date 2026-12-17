//! MROS's `orx` alone: `src/orx.rs`, the same file MROS's binary runs when started as `orx`,
//! for R1's evaluation container.
#[allow(dead_code, reason = "MROS's binary uses the rest of the module (the skill catalog, the commands doc)")]
#[path = "../../../src/orx.rs"]
mod orx;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(orx::main(&args));
}
