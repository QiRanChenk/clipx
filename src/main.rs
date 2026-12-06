#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod assets;
mod capture;
mod db;
mod hotkey;
mod i18n;
mod model;
mod platform;
mod settings;
mod theme;
mod tray;
mod ui;

use gpui::*;

fn main() {
    // `clipx --toggle history|favorites|settings|quit` talks to a running instance.
    let args: Vec<String> = std::env::args().collect();
    let cmd = args
        .iter()
        .position(|a| a == "--toggle" || a == "-t")
        .and_then(|i| args.get(i + 1).cloned())
        .unwrap_or_else(|| "history".into());
    let cmd = if cmd.starts_with("test") { args[args.iter().position(|a| *a == cmd).unwrap()..].join(" ") } else { cmd };
    if cmd == "status" || cmd.starts_with("test") {
        // print the running instance's state (testing aid)
        match std::net::TcpStream::connect(("127.0.0.1", app::ipc_port())) {
            Ok(mut s) => {
                use std::io::{Read, Write};
                let _ = writeln!(s, "{cmd}");
                let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                let mut out = String::new();
                let _ = s.read_to_string(&mut out);
                print!("{out}");
            }
            Err(_) => println!("not running"),
        }
        return;
    }
    if app::forward_to_running_instance(&cmd) {
        return;
    }

    let dir = app::data_dir();
    let _ = std::fs::create_dir_all(dir.join("logs"));
    if let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("logs").join("clipx.log")) {
        let _ = simplelog::WriteLogger::init(log::LevelFilter::Info, simplelog::Config::default(), f);
    }
    log::info!("clipx {} starting", env!("CARGO_PKG_VERSION"));
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}\n{}", std::backtrace::Backtrace::force_capture());
        default_hook(info);
    }));

    let application = gpui_platform::application().with_assets(assets::Assets);
    application.run(|cx: &mut App| {
        gpui_component::init(cx);
        cx.set_quit_mode(QuitMode::Explicit);
        #[cfg(target_os = "macos")]
        cx.set_activation_policy(ActivationPolicy::Accessory);
        if let Err(e) = app::init(cx) {
            log::error!("init failed: {e:#}");
            eprintln!("clipx failed to start: {e:#}");
            cx.quit();
        }
    });
}
