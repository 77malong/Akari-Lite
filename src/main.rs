#![windows_subsystem = "windows"]
include!("app.rs");

#[cfg(test)]
#[path = "../tests/unit/checks.rs"]
mod checks;
#[cfg(test)]
#[path = "../tests/unit/text.rs"]
mod text;

fn main() -> std::process::ExitCode {
    if desktop::existing() {
        return std::process::ExitCode::SUCCESS;
    }
    let software = std::env::args_os().any(|arg| arg == "--software");
    if let Err(e) = run(software) {
        desktop::message(&format!(
            "启动失败：{e}\n请尝试使用随附的「兼容启动」脚本。"
        ));
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}
