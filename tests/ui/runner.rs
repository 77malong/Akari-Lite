// The harness-free target runs winit on the main thread. Never start the client.
#![allow(dead_code, unused_imports)]
#[cfg(not(test))]
compile_error!("offline UI must be compiled as a Cargo test");
include!("../../src/app.rs");

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os("AKARI_NATIVE_TEST_OUT").is_none() {
        return Ok(());
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(210));
        std::process::exit(3);
    });
    run(std::env::args_os().any(|arg| arg == "--software"))
}
