//! Десктопный клиент системы мониторинга птицефабрики (Этап 3 ТЗ).
//!
//! GUI — eframe/egui, сеть — REST (PostgREST/GoTrue) + Realtime (WebSocket).
//! Все запросы выполняются в фоновом tokio-рантайме (см. `api`).

mod api;
mod config;
mod error;
mod ui;

use eframe::egui;

use api::Backend;
use config::Config;

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_target(false)
        .with_writer(std::io::stderr)
        .init();

    let (config, startup_error) = match Config::from_env() {
        Ok(config) => (config, None),
        Err(err) => {
            eprintln!("Конфигурация не загружена: {err}");
            (Config::placeholder(), Some(err.to_string()))
        }
    };

    let backend = Backend::spawn(config);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Мониторинг птицефабрики")
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([960.0, 640.0]),
        ..Default::default()
    };

    eframe::run_native(
        "poultry_farm_monitor",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, backend, startup_error)))),
    )
}
