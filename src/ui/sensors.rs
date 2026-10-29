//! Раздел «Датчики»: список датчиков + график показаний в реальном времени
//! (данные приходят из Realtime-подписки на `sensor_readings`).

use std::collections::HashMap;

use eframe::egui;
use egui_plot::{GridMark, Legend, Line, Plot, PlotPoints};

use crate::api::models::{Sensor, SensorReading};
use crate::api::Command;

use super::{realtime_badge, status_color, ScreenCtx};

pub struct SensorsState {
    pub loading: bool,
    selected: Option<String>,
    points: usize,
}

impl Default for SensorsState {
    fn default() -> Self {
        Self {
            loading: false,
            selected: None,
            points: 120,
        }
    }
}

impl SensorsState {
    /// Выбрать первый датчик после загрузки списка.
    pub fn autoselect(&mut self, sensors: &[Sensor]) {
        if self.selected.is_none() {
            self.selected = sensors.first().map(|s| s.id.clone());
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        ui.horizontal(|ui| {
            ui.heading("Мониторинг датчиков");
            ui.separator();
            ui.label(format!("датчиков: {}", ctx.data.sensors.len()));
            ui.separator();
            let (color, text) = realtime_badge(ctx.data.realtime);
            ui.colored_label(color, text);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(!self.loading, egui::Button::new("Обновить"))
                    .clicked()
                {
                    self.reload(ctx);
                }
                ui.add(
                    egui::Slider::new(&mut self.points, 20..=500)
                        .text("точек")
                        .fixed_decimals(0),
                );
            });
        });
        ui.add_space(4.0);

        self.ensure_loaded(ctx);

        egui::SidePanel::left("sensor_list")
            .resizable(true)
            .default_width(260.0)
            .show_inside(ui, |ui| {
                self.sensor_list(ui, ctx);
            });

        egui::CentralPanel::default().show_inside(ui, |ui| {
            self.chart(ui, ctx);
        });
    }

    fn reload(&mut self, ctx: &mut ScreenCtx<'_>) {
        self.loading = true;
        let token = ctx.token();
        ctx.backend.send(Command::LoadSensors { token });
        let token = ctx.token();
        ctx.backend.send(Command::LoadCells { token });
        // история выбранного датчика перезапрашивается заново
        if let Some(id) = self.selected.clone() {
            let token = ctx.token();
            ctx.backend.send(Command::LoadReadings {
                token,
                sensor_id: Some(id),
                limit: 300,
            });
        }
    }

    /// Ленивая загрузка истории выбранного датчика.
    fn ensure_loaded(&mut self, ctx: &mut ScreenCtx<'_>) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        if self.loading || ctx.data.readings_loaded.contains(&id) {
            return;
        }
        self.loading = true;
        let token = ctx.token();
        ctx.backend.send(Command::LoadReadings {
            token,
            sensor_id: Some(id),
            limit: 300,
        });
    }

    fn sensor_list(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        if ctx.data.sensors.is_empty() {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(if self.loading {
                    "Загрузка датчиков…"
                } else {
                    "Датчики не найдены. Проверь, применена ли миграция Этапа 1, \
                     и нажми «Обновить»."
                })
                .weak(),
            );
            return;
        }

        let cell_numbers: HashMap<&str, i32> = ctx
            .data
            .cells
            .iter()
            .map(|c| (c.id.as_str(), c.number))
            .collect();

        egui::ScrollArea::vertical().show(ui, |ui| {
            for sensor in ctx.data.sensors {
                let selected = self.selected.as_deref() == Some(sensor.id.as_str());
                let kind = sensor.r#type.as_deref().unwrap_or("sensor");
                let cell = cell_numbers
                    .get(sensor.cell_id.as_str())
                    .map(|n| format!("ячейка {n}"))
                    .unwrap_or_else(|| "—".into());
                let status = sensor.status.as_deref().unwrap_or("?");
                let label = format!("{kind} · {cell} · {status}");
                let row = ui.horizontal(|ui| {
                    ui.colored_label(status_color(status), "●");
                    ui.selectable_label(selected, label)
                });
                if row.inner.clicked() {
                    self.selected = Some(sensor.id.clone());
                }
            }
        });
    }

    fn chart(&mut self, ui: &mut egui::Ui, ctx: &mut ScreenCtx<'_>) {
        let Some(sensor_id) = self.selected.clone() else {
            ui.centered_and_justified(|ui| {
                ui.label(egui::RichText::new("Выбери датчик в списке слева.").weak());
            });
            return;
        };

        let sensor = ctx.data.sensors.iter().find(|s| s.id == sensor_id);
        let kind = sensor
            .and_then(|s| s.r#type.clone())
            .unwrap_or_else(|| "датчик".into());
        let cell_number = sensor.and_then(|s| {
            ctx.data
                .cells
                .iter()
                .find(|c| c.id == s.cell_id)
                .map(|c| c.number)
        });

        let series: Vec<[f64; 2]> = ctx
            .data
            .readings
            .get(&sensor_id)
            .map(|rows| rows.iter().filter_map(point).collect())
            .unwrap_or_default();
        let visible: Vec<[f64; 2]> = if series.len() > self.points {
            series[series.len() - self.points..].to_vec()
        } else {
            series.clone()
        };

        // шапка со статистикой
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(kind.clone()).strong());
            if let Some(number) = cell_number {
                ui.label(format!("· ячейка {number}"));
            }
            ui.separator();
            match visible.last() {
                Some(last) => {
                    ui.label(format!("сейчас: {:.2}", last[1]));
                    let min = visible.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
                    let max = visible.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
                    ui.label(format!("min {:.2} · max {:.2}", min, max));
                }
                None => {
                    ui.label(egui::RichText::new("нет данных").weak());
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("точек: {}", visible.len())).small().weak(),
                );
                if !ctx.data.readings_loaded.contains(&sensor_id) && self.loading {
                    ui.spinner();
                }
            });
        });

        if visible.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(
                        "Пока нет показаний.\n\
                         Запусти генератор в WEB_LAB или подожди потока из Realtime.",
                    )
                    .weak(),
                );
            });
            return;
        }

        let name = format!("{kind}{}", cell_number.map(|n| format!(" · {n}")).unwrap_or_default());
        Plot::new(format!("chart_{sensor_id}"))
            .height(ui.available_height().max(200.0) - 8.0)
            .legend(Legend::default())
            .x_axis_formatter(|mark: GridMark, _range: &std::ops::RangeInclusive<f64>| format_time(mark.value))
            .show(ui, |plot_ui| {
                plot_ui.line(Line::new(PlotPoints::from(visible)).name(name));
            });
    }
}

fn point(reading: &SensorReading) -> Option<[f64; 2]> {
    let timestamp = reading.timestamp?;
    Some([timestamp.timestamp() as f64 + timestamp.timestamp_subsec_nanos() as f64 * 1e-9, reading.value])
}

fn format_time(seconds: f64) -> String {
    chrono::DateTime::from_timestamp(seconds as i64, 0)
        .map(|t| t.format("%H:%M:%S").to_string())
        .unwrap_or_default()
}
