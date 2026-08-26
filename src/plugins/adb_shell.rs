//! ADB Shell 终端插件。
//!
//! 用户输入命令后通过 `tokio::spawn` 异步执行 `adb shell <cmd>`，
//! 结果经 `crossbeam-channel` 回传，由 `poll_updates` 增量消费并渲染。

use crate::core::adb::AdbExecutor;
use crate::plugins::WorkCraftPlugin;
use crossbeam_channel::{Receiver, Sender, unbounded};
use eframe::egui;

/// 日志类别，用于差异化着色。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogKind {
    Command,
    Stdout,
    Stderr,
    System,
}

/// 单条日志。
#[derive(Clone, Debug)]
pub struct LogEntry {
    pub text: String,
    pub kind: LogKind,
}

pub struct AdbShellPlugin {
    command_input: String,
    logs: Vec<LogEntry>,
    tx: Sender<LogEntry>,
    rx: Receiver<LogEntry>,
    is_running: bool,
}

impl Default for AdbShellPlugin {
    fn default() -> Self {
        let (tx, rx) = unbounded();
        Self {
            command_input: String::new(),
            logs: vec![LogEntry {
                text: "[System] WorkCraft AdbShell 引擎就绪".to_string(),
                kind: LogKind::System,
            }],
            tx,
            rx,
            is_running: false,
        }
    }
}

impl AdbShellPlugin {
    /// 清洗输入命令：trim 后为空则返回 `None`，否则返回 `Some(命令)`。
    fn prepare_command(input: &str) -> Option<String> {
        let cmd = input.trim();
        if cmd.is_empty() {
            None
        } else {
            Some(cmd.to_string())
        }
    }

    fn execute_cmd(&mut self, ctx: egui::Context) {
        // 空命令或运行中均不触发
        let Some(cmd) = Self::prepare_command(&self.command_input) else {
            return;
        };
        if self.is_running {
            return;
        }

        self.is_running = true;
        self.logs.push(LogEntry {
            text: format!("$ adb shell {cmd}"),
            kind: LogKind::Command,
        });

        let tx = self.tx.clone();
        self.command_input.clear();

        tokio::spawn(async move {
            match AdbExecutor::shell(&cmd).await {
                Ok(output) => {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    let stderr = String::from_utf8_lossy(&output.stderr);

                    for line in stdout.lines() {
                        let _ = tx.send(LogEntry {
                            text: line.to_string(),
                            kind: LogKind::Stdout,
                        });
                    }
                    for line in stderr.lines() {
                        let _ = tx.send(LogEntry {
                            text: format!("[Error] {line}"),
                            kind: LogKind::Stderr,
                        });
                    }
                }
                Err(e) => {
                    let _ = tx.send(LogEntry {
                        text: format!("[Fatal] 执行 adb 失败: {e}"),
                        kind: LogKind::Stderr,
                    });
                }
            }

            ctx.request_repaint();
        });
    }
}

impl WorkCraftPlugin for AdbShellPlugin {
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
                        let text = egui::RichText::new(&log.text).monospace().small();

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_command_trims_and_rejects_empty() {
        assert_eq!(AdbShellPlugin::prepare_command("  "), None);
        assert_eq!(AdbShellPlugin::prepare_command(""), None);
        assert_eq!(
            AdbShellPlugin::prepare_command("  getprop ro.build.version.release  "),
            Some("getprop ro.build.version.release".to_string())
        );
    }
}
