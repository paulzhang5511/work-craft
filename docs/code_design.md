
    fn title(&self) -> &'static str {
        "ADB Shell"
    }

    fn icon(&self) -> &'static str {
        "🐚"
    }

    fn poll_updates(&mut self) {
        while let Ok(log) = self.rx.try_recv() {
            self.logs.push(log);
            self.is_running = false;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.heading("🐚 ADB Shell 终端");
        ui.separator();

        egui::Frame::canvas(ui.style()).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(380.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for log in &self.logs {
                        let text = egui::RichText::new(&log.text)
                            .font(egui::TextStyle::Monospace)
                            .small();

                        let formatted = match log.kind {
                            LogKind::Command => text.strong(),
                            LogKind::Stderr => text.color(egui::Color32::LIGHT_RED),
                            LogKind::System => text.italics(),
                            LogKind::Stdout => text,
                        };
                        ui.label(formatted);
                    }
                });
        });

        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.label("$ adb shell");
            let response = ui.add_enabled(
                !self.is_running,
                egui::TextEdit::singleline(&mut self.command_input)
                    .hint_text("输入 Shell 命令，回车发送"),
            );

            if !self.is_running {
                if (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    || ui.button("发送").clicked()
                {
                    self.execute_cmd(ctx.clone());
                }
            } else {
                ui.spinner();
            }

            if ui.button("清屏").clicked() {
                self.logs.clear();
            }
        });
    }
}

```

---

### 5.4 📱 ADB 屏幕实时捕捉插件 (`src/plugins/adb_screencap.rs`)

```rust
use crate::core::adb::AdbExecutor;
use crate::plugins::WorkCraftPlugin;
use crossbeam_channel::{unbounded, Receiver, Sender};
use eframe::egui;
use image::GenericImageView;
use std::time::{Duration, Instant};

pub struct FramePayload {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<egui::Color32>,
    pub elapsed_ms: u128,
}

pub enum AutoCaptureControl {
    Start { interval_ms: u64 },
    Stop,
}

pub struct AdbScreencapPlugin {
    interval_ms: u64,
    auto_refresh: bool,
    is_capturing: bool,
    texture: Option<egui::TextureHandle>,
    status_msg: String,
    frame_rx: Receiver<Result<FramePayload, String>>,
    control_tx: Sender<AutoCaptureControl>,
    frame_tx_clone: Sender<Result<FramePayload, String>>,
}

impl Default for AdbScreencapPlugin {
    fn default() -> Self {
        let (frame_tx, frame_rx) = unbounded();
        let (control_tx, control_rx) = unbounded::<AutoCaptureControl>();

        let frame_tx_worker = frame_tx.clone();

        // 🚀 后台 Tokio 定时轮询常驻 Task
        tokio::spawn(async move {
            let mut active_interval: Option<tokio::time::Interval> = None;

            loop {
                // 读取控制指令
                if let Ok(ctrl) = control_rx.try_recv() {
                    match ctrl {
                        AutoCaptureControl::Start { interval_ms } => {
                            let mut interval = tokio::time::interval(Duration::from_millis(interval_ms));
                            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                            active_interval = Some(interval);
                        }
                        AutoCaptureControl::Stop => {
                            active_interval = None;
                        }
                    }
                }

                // 执行定时抓图
                if let Some(ref mut interval) = active_interval {
                    interval.tick().await;
                    let res = Self::capture_once_async().await;
                    let _ = frame_tx_worker.send(res);
                } else {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        });

        Self {
            interval_ms: 500,
            auto_refresh: false,
            is_capturing: false,
            texture: None,
            status_msg: "就绪 (Crossbeam 驱动)".to_string(),
            frame_rx,
            control_tx,
            frame_tx_clone: frame_tx,
        }
    }
}

impl AdbScreencapPlugin {
    async fn capture_once_async() -> Result<FramePayload, String> {
        let start = Instant::now();

        let output = AdbExecutor::exec_out(&["screencap", "-p"])
            .await
            .map_err(|e| format!("执行 adb 失败: {}", e))?;

        if !output.status.success() {
            let err_str = String::from_utf8_lossy(&output.stderr);
            return Err(format!("ADB 截图错误: {}", err_str));
        }

        let bytes = output.stdout;
        if bytes.is_empty() {
            return Err("获取的截图数据为空".to_string());
        }

        // 转移至解包 Blocking 线程池处理 PNG 解码
        tokio::task::spawn_blocking(move || {
            let img = image::load_from_memory(&bytes)
                .map_err(|e| format!("解析图片失败: {}", e))?;

            let (width, height) = img.dimensions();
            let rgba = img.to_rgba8();
            let raw_pixels = rgba.as_raw();

            let mut pixels = Vec::with_capacity((width * height) as usize);
            for chunk in raw_pixels.chunks_exact(4) {
                pixels.push(egui::Color32::from_rgba_unmultiplied(
                    chunk[0], chunk[1], chunk[2], chunk[3],
                ));
            }

            Ok(FramePayload {
                width: width as usize,
                height: height as usize,
                pixels,
                elapsed_ms: start.elapsed().as_millis(),
            })
        })
        .await
        .map_err(|e| format!("派发线程池失败: {}", e))?
    }

    pub fn trigger_manual_capture(&mut self, ctx: egui::Context) {
        if self.is_capturing {
            return;
        }

        self.is_capturing = true;
        let tx = self.frame_tx_clone.clone();

        tokio::spawn(async move {
            let res = Self::capture_once_async().await;
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }
}

impl WorkCraftPlugin for AdbScreencapPlugin {
    fn title(&self) -> &'static str {
        "实时截图"
    }

    fn icon(&self) -> &'static str {
        "📱"
    }

    fn poll_updates(&mut self) {
        while let Ok(res) = self.frame_rx.try_recv() {
            self.is_capturing = false;
            match res {
                Ok(payload) => {
                    self.status_msg = format!(
                        "截图成功 ({x}x{y}, 耗时 {ms}ms)",
                        x = payload.width,
                        y = payload.height,
                        ms = payload.elapsed_ms
                    );

                    let color_image = egui::ColorImage {
                        size: [payload.width, payload.height],
                        pixels: payload.pixels,
                    };

                    self.texture = Some(egui::Context::default().load_texture(
                        "adb_screencap",
                        color_image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                Err(err) => {
                    self.status_msg = format!("错误: {}", err);
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.heading("📱 ADB 屏幕实时捕捉");
        ui.separator();

        ui.horizontal(|ui| {
            if ui.button("📸 立即截图").clicked() && !self.is_capturing {
                self.trigger_manual_capture(ctx.clone());
            }

            if ui.checkbox(&mut self.auto_refresh, "🔄 自动刷新").changed() {
                if self.auto_refresh {
                    let _ = self.control_tx.send(AutoCaptureControl::Start {
                        interval_ms: self.interval_ms,
                    });
                } else {
                    let _ = self.control_tx.send(AutoCaptureControl::Stop);
                }
            }

            ui.label("刷新间隔(ms):");
            let drag_resp = ui.add(
                egui::DragValue::new(&mut self.interval_ms)
                    .clamp_range(100..=5000)
                    .speed(50),
            );

            if drag_resp.changed() && self.auto_refresh {
                let _ = self.control_tx.send(AutoCaptureControl::Start {
                    interval_ms: self.interval_ms,
                });
            }

            if self.is_capturing {
                ui.spinner();
            }
        });

        ui.label(egui::RichText::new(&self.status_msg).small().italics());
        ui.add_space(8.0);

        egui::Frame::canvas(ui.style()).show(ui, |ui| {
            egui::ScrollArea::both().show(ui, |ui| {
                if let Some(ref texture) = self.texture {
                    let max_size = ui.available_size();
                    ui.image((texture.id(), max_size));
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.label("📷 暂无截图画面，点击“立即截图”或开启“自动刷新”");
                    });
                }
            });
        });
    }
}

```

---

### 5.5 App 全局状态管理器与主入口 (`src/app.rs` & `src/main.rs`)

**`src/app.rs`**

```rust
use crate::plugins::{adb_screencap::AdbScreencapPlugin, adb_shell::AdbShellPlugin, WorkCraftPlugin};
use eframe::egui;

pub struct WorkCraftApp {
    plugins: Vec<Box<dyn WorkCraftPlugin>>,
    active_plugin_index: usize,
}

impl Default for WorkCraftApp {
    fn default() -> Self {
        Self {
            plugins: vec![
                Box::new(AdbShellPlugin::default()),
                Box::new(AdbScreencapPlugin::default()),
            ],
            active_plugin_index: 0,
        }
    }
}

impl eframe::App for WorkCraftApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &eframe::Frame) {
        if let Some(plugin) = self.plugins.get_mut(self.active_plugin_index) {
            plugin.poll_updates();
        }

        egui::SidePanel::left("workcraft_sidebar")
            .resizable(false)
            .default_width(160.0)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ui.heading("🛠️ WorkCraft");
                ui.separator();
                ui.add_space(4.0);

                for (idx, plugin) in self.plugins.iter().enumerate() {
                    let label = format!("{} {}", plugin.icon(), plugin.title());
                    if ui.selectable_label(self.active_plugin_index == idx, label).clicked() {
                        self.active_plugin_index = idx;
                    }
                }
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(plugin) = self.plugins.get_mut(self.active_plugin_index) {
                plugin.ui(ui, ctx);
            }
        });
    }
}

```

**`src/main.rs`**

```rust
mod app;
mod config;
mod core;
mod plugins;

use app::WorkCraftApp;
use eframe::egui;

#[tokio::main]
async fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt::init();
    tracing::info!("Starting WorkCraft Async Core Engine...");

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 600.0])
            .with_title("WorkCraft - Modular ADB Toolkit"),
        ..Default::default()
    };

    eframe::run_native(
        "WorkCraft",
        native_options,
        Box::new(|_cc| Ok(Box::new(WorkCraftApp::default()))),
    )
}

```