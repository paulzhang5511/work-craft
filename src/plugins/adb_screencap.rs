//! ADB 实时截图插件。
//!
//! 通过 `adb exec-out screencap -p` 获取 PNG 字节流，后台解码后经
//! `crossbeam-channel` 回传画面帧，`poll_updates` 消费并在 `ui` 中转为纹理渲染。

use crate::core::adb::AdbExecutor;
use crate::plugins::WorkCraftPlugin;
use crossbeam_channel::{Receiver, Sender, unbounded};
use eframe::egui;
use image::GenericImageView;
use std::time::{Duration, Instant};

/// 一帧截图数据。
pub struct FramePayload {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<egui::Color32>,
    pub elapsed_ms: u128,
}

/// 发送给后台常驻任务的自动抓图控制指令。
pub enum AutoCaptureControl {
    Start { interval_ms: u64 },
    Stop,
}

pub struct AdbScreencapPlugin {
    interval_ms: u64,
    auto_refresh: bool,
    is_capturing: bool,
    texture: Option<egui::TextureHandle>,
    /// 已收到但尚未加载为纹理的最新帧
    pending_frame: Option<FramePayload>,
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

        // 后台常驻任务：消费控制指令，并按间隔定时抓图
        tokio::spawn(async move {
            let mut active_interval: Option<tokio::time::Interval> = None;

            loop {
                while let Ok(ctrl) = control_rx.try_recv() {
                    match ctrl {
                        AutoCaptureControl::Start { interval_ms } => {
                            let mut interval =
                                tokio::time::interval(Duration::from_millis(interval_ms));
                            interval
                                .set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                            active_interval = Some(interval);
                        }
                        AutoCaptureControl::Stop => {
                            active_interval = None;
                        }
                    }
                }

                if let Some(ref mut interval) = active_interval {
                    interval.tick().await;
                    let res = Self::capture_once().await;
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
            pending_frame: None,
            status_msg: "就绪（单设备模式）".to_string(),
            frame_rx,
            control_tx,
            frame_tx_clone: frame_tx,
        }
    }
}

impl AdbScreencapPlugin {
    /// 执行一次截图并解码为 `FramePayload`。
    async fn capture_once() -> Result<FramePayload, String> {
        let start = Instant::now();

        let output = AdbExecutor::exec_out(&["screencap", "-p"])
            .await
            .map_err(|e| format!("执行 adb 失败: {e}"))?;

        if !output.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            return Err(format!("ADB 截图错误: {err}"));
        }

        let bytes = output.stdout;
        if bytes.is_empty() {
            return Err("获取的截图数据为空".to_string());
        }

        // PNG 解码为阻塞操作，转入阻塞线程池，避免卡顿 egui 主线程
        tokio::task::spawn_blocking(move || {
            let img = image::load_from_memory(&bytes).map_err(|e| format!("解析图片失败: {e}"))?;

            let (width, height) = img.dimensions();
            let rgba = img.to_rgba8();
            let raw = rgba.as_raw();

            let mut pixels = Vec::with_capacity((width * height) as usize);
            for chunk in raw.chunks_exact(4) {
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
        .map_err(|e| format!("线程派发失败: {e}"))?
    }

    /// 触发一次手动截图。
    fn trigger_manual_capture(&mut self, ctx: egui::Context) {
        if self.is_capturing {
            return;
        }

        self.is_capturing = true;
        let tx = self.frame_tx_clone.clone();

        tokio::spawn(async move {
            let res = Self::capture_once().await;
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
                        "截图成功 ({}x{}, 耗时 {}ms)",
                        payload.width, payload.height, payload.elapsed_ms
                    );
                    self.pending_frame = Some(payload);
                }
                Err(err) => {
                    self.status_msg = format!("错误: {err}");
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
                    .range(100..=5000)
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

        // 将待渲染帧转换为纹理（纹理创建需在拥有 Context 的 ui 阶段完成）
        if let Some(payload) = self.pending_frame.take() {
            let color_image =
                egui::ColorImage::new([payload.width, payload.height], payload.pixels);
            self.texture =
                Some(ctx.load_texture("adb_screencap", color_image, egui::TextureOptions::LINEAR));
        }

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
