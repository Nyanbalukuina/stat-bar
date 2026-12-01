#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod battery;
mod fps;
mod gpu;
mod metrics;
mod settings;
mod ui;
mod win;

fn main() -> std::process::ExitCode {
    let mut demo = false;
    let mut smoke = false;
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--demo" => demo = true,
            "--smoke-ui" => smoke = true,
            "--probe" => {
                let mut system = metrics::SystemSampler::default();
                let _ = system.read();
                std::thread::sleep(std::time::Duration::from_millis(180));
                println!("System: {:#?}", system.read());
                let gpu = gpu::GpuSampler::new();
                for (key, name) in gpu.names() {
                    println!("GPU {name}: {:?}", gpu.read(Some(&key)));
                }
                let batteries = battery::Sampler::new().read();
                println!("Peripheral batteries: {batteries:?}");
                println!("CPU temperature: {:?}", metrics::cpu_temperature());
                println!("Taskbars: {:?}", ui::taskbar::find());
                return std::process::ExitCode::SUCCESS;
            }
            _ => return std::process::ExitCode::FAILURE,
        }
    }
    match ui::run(demo, smoke) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            win::show_error(&error.to_string());
            std::process::ExitCode::FAILURE
        }
    }
}
