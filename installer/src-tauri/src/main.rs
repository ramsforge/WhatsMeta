#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use whatsmeta_setup_lib::ops;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cfg = ops::parse_cli_args(&args, env!("CARGO_PKG_VERSION"));
    whatsmeta_setup_lib::run_with_config(cfg);
}
