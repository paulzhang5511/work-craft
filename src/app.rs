//! 应用全局状态与插件调度。

use crate::config::AppConfig;
use crate::plugins::{
    WorkCraftPlugin, adb_screencap::AdbScreencapPlugin, adb_shell::AdbShellPlugin,
};
use eframe::egui;

pub struct WorkCraftApp {
    plugins: Vec<Box<dyn WorkCraftPlugin>>,
    active_plugin_index: usize,
    theme_preference: egui::ThemePreference,
    sidebar_collapsed: bool,
}

impl WorkCraftApp {
    pub fn new(config: AppConfig) -> Self {
        let theme_preference = match config.theme.as_str() {
            "Light" => egui::ThemePreference::Light,
            _ => egui::ThemePreference::Dark,
        };

        Self {
            plugins: vec![
                Box::new(AdbShellPlugin::default()),
                Box::new(AdbScreencapPlugin::default()),
            ],
            active_plugin_index: 0,
            theme_preference,
            sidebar_collapsed: config.sidebar_collapsed,
        }
    }
}

impl eframe::App for WorkCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // 仅轮询当前激活插件的后台事件
        if let Some(plugin) = self.plugins.get_mut(self.active_plugin_index) {
            plugin.poll_updates();
        }

        let ctx = ui.ctx().clone();

        // 应用当前主题偏好
        ctx.set_theme(self.theme_preference);

        egui::Panel::top("workcraft_topbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("🛠️ WorkCraft - Android ADB Tools").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // 侧边栏折叠开关
                    if ui.button("⮞▾ 侧栏").clicked() {
                        self.sidebar_collapsed = !self.sidebar_collapsed;
                    }

                    // 主题切换
                    let mut theme = self.theme_preference;
                    ui.selectable_value(&mut theme, egui::ThemePreference::Dark, "🌙 Dark");
                    ui.selectable_value(&mut theme, egui::ThemePreference::Light, "☀ Light");
                    if theme != self.theme_preference {
                        self.theme_preference = theme;
                        ctx.set_theme(theme);
                    }
                });
            });
        });

        egui::Panel::left("workcraft_sidebar")
            .resizable(false)
            .default_size(160.0)
            .show_collapsible(ui, &mut self.sidebar_collapsed, |ui| {
                ui.add_space(8.0);
                ui.heading("PLUGINS");
                ui.separator();
                ui.add_space(4.0);

                for (idx, plugin) in self.plugins.iter().enumerate() {
                    let label = format!("{} {}", plugin.icon(), plugin.title());
                    if ui
                        .selectable_label(self.active_plugin_index == idx, label)
                        .clicked()
                    {
                        self.active_plugin_index = idx;
                    }
                }
            });

        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(plugin) = self.plugins.get_mut(self.active_plugin_index) {
                plugin.ui(ui, &ctx);
            }
        });
    }
}
