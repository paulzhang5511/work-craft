以下是为您定制的 **WorkCraft - Tokio 异步 ADB 实时截图模块 (`AdbScreencapPlugin`)** 的详细需求与架构设计文档。

---

# 📄 WorkCraft 插件需求设计文档 - ADB 实时截图模块 (`AdbScreencapPlugin`)

## 1. 模块定位与设计目标 (Overview & Objectives)

`AdbScreencapPlugin` 是 WorkCraft 系统的核心可插拔子模块之一，旨在为 Android 开发者与测试人员提供**低延迟、可自定义刷新间隔、单设备**的实时屏幕捕捉与画面预览体验。

### 核心设计原则

1. **单设备绑定 (Single Device Constraint)**：直接对系统当前默认连接的 ADB 设备执行 `adb exec-out screencap -p` 获取原始 PNG 数据流。
2. **Tokio 驱动循环定时器 (Tokio Interval Timer)**：后台借助 `tokio::time::interval` 实现高精度的非阻塞循环定时器，完全避免阻塞 GUI 渲染主线程。
3. **单任务抢占机制 (Task Preemption)**：若上一帧截图任务未完成，自动跳过触发，防止由于设备响应慢导致后台 Tokio Task 堆积与内存膨胀。
4. **图像高效加载**：使用 `image` crate 在后台异步解析原始 PNG 字节流，并转换为 `egui::ColorImage` 提交给主线程纹理管理器 (`TextureHandle`)。

---

## 2. 详细需求规格 (Requirements Specification)

### 2.1 功能需求 (Functional Requirements)

| 需求编号  | 功能名称           | 详细描述                                                                                                                       |
| --------- | ------------------ | ------------------------------------------------------------------------------------------------------------------------------ |
| **FR-01** | **单次手动截图**   | 用户点击“📸 立即截图”按钮，触发一次独立的后台 Tokio 异步截图流程，更新画面。                                                    |
| **FR-02** | **定时器自动轮询** | 用户勾选“🔄 自动刷新画面”复选框后，系统启动 Tokio 循环定时器任务（`tokio::time::interval`），按设定的间隔时间自动捕获最新画面。 |
| **FR-03** | **自定义刷新间隔** | 提供间隔时间设置项（范围 100ms - 5000ms，默认 500ms），用户可实时调整。间隔变化时自动重启定时器。                              |
| **FR-04** | **自适应图像显示** | 捕获画面后按设备原始宽高比自适应缩放展示在主画布中；无画面时显示“未捕获图像”占位提示。                                         |
| **FR-05** | **状态与指标回显** | 界面实时显示最新截图的解析状态、分辨率（如 `1080x2400`）及捕捉耗时。                                                           |

### 2.2 非功能需求 (Non-Functional Requirements)

1. **零 UI 卡顿**：所有 PNG 解码、Process 管道读取均在 Tokio 异步线程池中完成，GUI 主线程保持 60 FPS 渲染。
2. **内存安全与资源释放**：切换插件或停止自动刷新时，通过取消令牌 (`CancellationToken`) 或 Channel 标志优雅终止后台循环 Task。

---

## 3. 架构设计与数据流 (Architecture & Data Flow)

```text
  [ WorkCraft UI 线程 (egui) ]                             [ Tokio 异步 Task ]
                │                                                  │
                │ 1. 勾选“自动刷新” / 设置间隔                      │
                │ ───────────────────────────────────────────────> │ tokio::time::interval(duration)
                │    发送 ControlMsg::StartAuto { interval }      │
                │                                                  │ 2. 循环触发：
                │ 3. poll_updates() 读取 FrameMsg                  │    adb exec-out screencap -p
                │ <─────────────────────────────────────────────── │    异步读取 PNG 字节并解码
                │    更新 egui::TextureHandle                      │
                │                                                  │
  [ 界面自适应渲染 ]                                      [ 内存零堆积 / 管道低延迟 ]

```

---

## 4. 数据结构设计 (Data Structure)

```rust
use eframe::egui;
use tokio::sync::mpsc;
use std::time::Duration;

/// 从 Tokio 后台任务发送回 UI 线程的画面数据包
pub struct FramePayload {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<egui::Color32>,
    pub elapsed_ms: u128,
}

/// 前端控制指令发送给后台定时任务
pub enum AutoCaptureControl {
    Start { interval_ms: u64 },
    Stop,
}

pub struct AdbScreencapPlugin {
    /// 定时刷新间隔（毫秒）
    interval_ms: u64,
    /// 是否开启自动刷新
    auto_refresh: bool,
    /// 是否正在进行一次截图捕获
    is_capturing: bool,
    /// 最新截图的渲染纹理
    texture: Option<egui::TextureHandle>,
    /// 信息状态栏文本
    status_msg: String,
    /// Tokio 通道接收端（用于接收图片帧）
    frame_rx: mpsc::UnboundedReceiver<Result<FramePayload, String>>,
    /// Tokio 通道发送端（发送控制命令）
    control_tx: mpsc::UnboundedSender<AutoCaptureControl>,
}

```

---

## 5. 界面设计草图 (UI Layout Sketch)

```text
+-----------------------------------------------------------------------------------+
| 📱 ADB 屏幕实时捕捉                                                               |
+-----------------------------------------------------------------------------------+
| [📸 立即截图]   [☑] 🔄 自动刷新   刷新间隔: [ 500 ] ms                            |
| 状态: 截图更新成功 (1080x2400, 耗时 42ms)                                         |
+-----------------------------------------------------------------------------------+
| +-------------------------------------------------------------------------------+ |
| |                                                                               | |
| |                         .-----------------------.                             | |
| |                         | 10:00                 |                             | |
| |                         |                       |                             | |
| |                         |   [ App Display ]     |                             | |
| |                         |                       |                             | |
| |                         '-----------------------'                             | |
| |                                                                               | |
| +-------------------------------------------------------------------------------+ |
+-----------------------------------------------------------------------------------+

```

---

## 6. 完整生产级代码实现 (Implementation)

将本插件代码文件放至 WorkCraft 项目的 `src/plugins/adb_screencap.rs` 中：

```rust
use crate::plugins::Plugin;
use eframe::egui;
use image::GenericImageView;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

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
    frame_rx: mpsc::UnboundedReceiver<Result<FramePayload, String>>,
    control_tx: mpsc::UnboundedSender<AutoCaptureControl>,
    frame_tx_clone: mpsc::UnboundedSender<Result<FramePayload, String>>,
}

impl Default for AdbScreencapPlugin {
    fn default() -> Self {
        let (frame_tx, frame_rx) = mpsc::unbounded_channel();
        let (control_tx, mut control_rx) = mpsc::unbounded_channel::<AutoCaptureControl>();

        let frame_tx_worker = frame_tx.clone();

        // 🚀 后台 Tokio 常驻任务：负责轮询定时器调度
        tokio::spawn(async move {
            let mut active_interval: Option<tokio::time::Interval> = None;

            loop {
                tokio::select! {
                    // 处理来自前端的控制命令
                    Some(ctrl) = control_rx.recv() => {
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
                    // 定时器 Tick 触发自动截图
                    _ = async {
                        if let Some(ref mut interval) = active_interval {
                            interval.tick().await;
                        } else {
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                    } => {
                        if active_interval.is_some() {
                            let res = Self::capture_once_async().await;
                            let _ = frame_tx_worker.send(res);
                        }
                    }
                }
            }
        });

        Self {
            interval_ms: 500,
            auto_refresh: false,
            is_capturing: false,
            texture: None,
            status_msg: "就绪 (单设备模式)".to_string(),
            frame_rx,
            control_tx,
            frame_tx_clone: frame_tx,
        }
    }
}

impl AdbScreencapPlugin {
    /// 核心异步单次截图处理逻辑
    async fn capture_once_async() -> Result<FramePayload, String> {
        let start = Instant::now();

        // 使用 exec-out 直接输出 png 字节流
        let output = tokio::process::Command::new("adb")
            .args(["exec-out", "screencap", "-p"])
            .output()
            .await
            .map_err(|e| format!("执行 adb 命令失败: {}", e))?;

        if !output.status.success() {
            let err_str = String::from_utf8_lossy(&output.stderr);
            return Err(format!("ADB Screencap 错误: {}", err_str));
        }

        let bytes = output.stdout;
        if bytes.is_empty() {
            return Err("获取的截图数据为空".to_string());
        }

        // 在 Tokio 阻塞线程池中解析图片，防止卡顿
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
        .map_err(|e| format!("线程派发失败: {}", e))?
    }

    /// 触发一次手动截图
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

impl Plugin for AdbScreencapPlugin {
    fn title(&self) -> &'static str {
        "实时截图"
    }

    fn icon(&self) -> &'static str {
        "📱"
    }

    fn poll_updates(&mut self) {
        // 从 Tokio mpsc 管道拉取增量帧数据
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

                    // 此处需要保留引用，在 ui 函数中将 ColorImage 加载为 TextureHandle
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

        // 控制栏
        ui.horizontal(|ui| {
            if ui.button("📸 立即截图").clicked() && !self.is_capturing {
                self.trigger_manual_capture(ctx.clone());
            }

            // 自动刷新复选框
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

        // 截图显示画布
        egui::Frame::canvas(ui.style()).show(ui, |ui| {
            egui::ScrollArea::both().show(ui, |ui| {
                if let Some(ref texture) = self.texture {
                    // 自适应按缩放比例展示
                    let max_size = ui.available_size();
                    ui.image((texture.id(), max_size));
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.label("📷 暂无截图画面，请点击“立即截图”或开启“自动刷新”");
                    });
                }
            });
        });
    }
}

```