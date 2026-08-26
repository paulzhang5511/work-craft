为了将 `AdbShellPlugin` 完美集成到 WorkCraft 系统中，我们需要在架构上将其设计为一个**符合 WorkCraft 插件 Trait 标准的核心模块**，以便与系统的菜单栏、侧边栏导航以及全局状态无缝对接。

以下是作为 **WorkCraft 系统核心组件** 时的完整需求与系统集成设计文档。

---

# 📄 WorkCraft 插件需求文档 - ADB Shell 终端模块 (`AdbShellPlugin`)

## 1. 系统定位与架构职责 (System Context & Role)

在 WorkCraft 系统中，`AdbShellPlugin` 扮演 **设备交互层 - 命令行终端** 的角色。

```text
+-------------------------------------------------------------------------------+
|                                WorkCraft 主窗口                               |
|  +-------------------+-----------------------------------------------------+  |
|  |   侧边导航栏      |               CentralPanel (核心内容区)              |  |
|  |                   |                                                     |  |
|  | 📱 设备连接        |  +-----------------------------------------------+  |  |
|  | 🐚 ADB Shell <----+--| AdbShellPlugin (当前激活插件)                     |  |  |
|  | 🖼️ 实时截图       |  |  • 异步通道监听 (poll_updates)                |  |  |
|  | 📦 应用管理       |  |  • 日志终端画布 (ScrollArea)                   |  |  |
|  |                   |  |  • 指令输入与响应 (TextEdit + Spinner)         |  |  |
|  |                   |  +-----------------------------------------------+  |  |
+-------------------------------------------------------------------------------+

```

### 集成规范与约束：

1. **实现统一 Trait**：实现 WorkCraft 系统的 `Plugin` Trait，提供 `title()`、`ui()` 和 `poll_updates()` 等标准接口。
2. **生命周期隔离**：插件的 Tokio 通道 (`mpsc`) 在插件初始化时建立，后台任务在独立 Task 中运行，不影响 WorkCraft 其他插件（如截图、文件管理）。
3. **单设备原则**：仅针对系统当前默认的 ADB 设备发送指令（直接执行 `adb shell <cmd>`）。

---

## 2. 插件需求规格 (Plugin Functional Requirements)

### 2.1 核心功能表

| 需求编号 | 功能名称 | WorkCraft 系统集成说明 |
| --- | --- | --- |
| **PF-01** | **插件标准契约** | 实现 `Plugin` Trait，包含插件标识、侧边栏图标/名称、生命周期更新函数。 |
| **PF-02** | **Tokio 异步任务派发** | 用户点击发送或按下 Enter 时，调用 `tokio::spawn` 启动异步进程执行 `adb shell`，完全解耦 UI 渲染线程。 |
| **PF-03** | **增量流式日志渲染** | 接收后台传输的 `LogEntry`，并使用 `egui::ScrollArea` + `Frame::canvas` 进行终端样式的高性能渲染。 |
| **PF-04** | **交互状态联动** | 当命令在后台执行时，输入框自动禁用，同时按钮切换为 `ui.spinner()`，提供流畅的状态反馈。 |
| **PF-05** | **轻量化控制** | 提供“清屏”与快捷发送功能，支持终端历史记录的自动探底滚动 (`stick_to_bottom`)。 |

---

## 3. WorkCraft 插件集成代码实现

以下代码演示如何将 `AdbShellPlugin` 按照标准插件架构集成到 WorkCraft 系统中。

### 3.1 插件 Trait 定义 (`src/plugins/mod.rs`)

```rust
use eframe::egui;

/// WorkCraft 所有插件必须实现的统一 Trait
pub trait Plugin {
    /// 插件在侧边栏显示的名称
    fn title(&self) -> &'static str;
    
    /// 插件的图标（Emoji 或图标字体）
    fn icon(&self) -> &'static str;

    /// 增量轮询后台异步事件（每帧由主框架调用）
    fn poll_updates(&mut self) {}

    /// 渲染插件主界面
    fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context);
}

pub mod adb_shell;

```

---

### 3.2 ADB Shell 插件实现 (`src/plugins/adb_shell.rs`)

```rust
use crate::plugins::Plugin;
use eframe::egui;
use tokio::sync::mpsc;

#[derive(Clone, Debug)]
pub enum LogKind {
    Command,
    Stdout,
    Stderr,
    System,
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub text: String,
    pub kind: LogKind,
}

pub struct AdbShellPlugin {
    command_input: String,
    logs: Vec<LogEntry>,
    tx: mpsc::UnboundedSender<LogEntry>,
    rx: mpsc::UnboundedReceiver<LogEntry>,
    is_running: bool,
}

impl Default for AdbShellPlugin {
    fn default() -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        Self {
            command_input: String::new(),
            logs: vec![LogEntry {
                text: "[System] WorkCraft Tokio ADB Shell Engine Ready.".to_string(),
                kind: LogKind::System,
            }],
            tx,
            rx,
            is_running: false,
        }
    }
}

impl AdbShellPlugin {
    fn execute_cmd(&mut self, ctx: egui::Context) {
        let input = self.command_input.trim().to_string();
        if input.is_empty() || self.is_running {
            return;
        }

        self.is_running = true;
        self.logs.push(LogEntry {
            text: format!("$ adb shell {}", input),
            kind: LogKind::Command,
        });

        let tx = self.tx.clone();
        self.command_input.clear();

        // 🚀 使用 Tokio 派生后台异步任务，不阻塞 egui 渲染主线程
        tokio::spawn(async move {
            let output = tokio::process::Command::new("adb")
                .args(["shell", &input])
                .output()
                .await;

            match output {
                Ok(res) => {
                    let stdout = String::from_utf8_lossy(&res.stdout);
                    let stderr = String::from_utf8_lossy(&res.stderr);

                    if !stdout.is_empty() {
                        for line in stdout.lines() {
                            let _ = tx.send(LogEntry {
                                text: line.to_string(),
                                kind: LogKind::Stdout,
                            });
                        }
                    }
                    if !stderr.is_empty() {
                        for line in stderr.lines() {
                            let _ = tx.send(LogEntry {
                                text: format!("[Error] {}", line),
                                kind: LogKind::Stderr,
                            });
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(LogEntry {
                        text: format!("[Fatal] Failed to run adb: {}", e),
                        kind: LogKind::Stderr,
                    });
                }
            }

            // 通知 GUI 进行增量重绘
            ctx.request_repaint();
        });
    }
}

impl Plugin for AdbShellPlugin {
    fn title(&self) -> &'static str {
        "ADB Shell"
    }

    fn icon(&self) -> &'static str {
        "🐚"
    }

    fn poll_updates(&mut self) {
        // 从 Tokio mpsc 管道收取增量日志
        while let Ok(log) = self.rx.try_recv() {
            self.logs.push(log);
            self.is_running = false;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.heading("🐚 ADB Shell 命令行终端");
        ui.separator();

        // 终端画布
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

                        let formatted_text = match log.kind {
                            LogKind::Command => text.strong(),
                            LogKind::Stderr => text.color(egui::Color32::LIGHT_RED),
                            LogKind::System => text.italics(),
                            LogKind::Stdout => text,
                        };

                        ui.label(formatted_text);
                    }
                });
        });

        ui.add_space(8.0);

        // 底部控制与输入栏
        ui.horizontal(|ui| {
            ui.label("$ adb shell");
            let response = ui.add_enabled(
                !self.is_running,
                egui::TextEdit::singleline(&mut self.command_input)
                    .hint_text("输入命令（如: getprop）按 Enter 发送"),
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

### 3.3 WorkCraft 应用入口主框架 (`src/main.rs`)

```rust
mod plugins;

use eframe::egui;
use plugins::{adb_shell::AdbShellPlugin, Plugin};

pub struct WorkCraftApp {
    plugins: Vec<Box<dyn Plugin>>,
    active_plugin_index: usize,
}

impl Default for WorkCraftApp {
    fn default() -> Self {
        Self {
            plugins: vec![
                Box::new(AdbShellPlugin::default()),
                // 可以在此加入其他 WorkCraft 插件：
                // Box::new(AdbScreenCapPlugin::default()),
                // Box::new(AdbAppManagerPlugin::default()),
            ],
            active_plugin_index: 0,
        }
    }
}

impl eframe::App for WorkCraftApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &eframe::Frame) {
        // 轮询当前激活插件的后台 Tokio 事件
        if let Some(plugin) = self.plugins.get_mut(self.active_plugin_index) {
            plugin.poll_updates();
        }

        // 1. 左侧边导航栏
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

        // 2. 中央内容主区域
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(plugin) = self.plugins.get_mut(self.active_plugin_index) {
                plugin.ui(ui, ctx);
            }
        });
    }
}

#[tokio::main]
async fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt::init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 560.0])
            .with_title("WorkCraft - Android Developer Tools"),
        ..Default::default()
    };

    eframe::run_native(
        "WorkCraft",
        options,
        Box::new(|_cc| Ok(Box::new(WorkCraftApp::default()))),
    )
}

```