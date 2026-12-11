#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use winit::event_loop::{ControlFlow, EventLoop};

use pentab::app::{PentabApp, UserEvent};
use pentab::config::AppConfig;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let config = AppConfig::load();
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .expect("create winit event loop");
    event_loop.set_control_flow(ControlFlow::Wait);

    let proxy = event_loop.create_proxy();
    let mut app = PentabApp::new(proxy, config);
    if let Err(err) = event_loop.run_app(&mut app) {
        log::error!("Application loop exited with error: {err}");
    }
}
