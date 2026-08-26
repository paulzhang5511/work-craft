# Spec: WorkCraft — Modular ADB Toolkit

> 本规格由 [prd_v1.md](docs/prd_v1.md)、[code_design.md](docs/code_design.md)、
> [adb_shell_v1.md](docs/adb_shell_v1.md)、[adb_screencap_v1.md](docs/adb_screencap_v1.md)
> 四份需求文档综合整理而成。文档间存在少量不一致（Trait 命名、channel 类型、设备模式、
> SQLite 范围），统一以 **prd_v1（总体需求）+ code_design（最新代码结构）** 为权威基线，
> 分歧点列于文末「开放问题」。

---

## 1. Objective（目标）

WorkCraft 是一款基于 Rust (`eframe`/`egui`) 的跨平台 Android ADB 辅助工具，面向 Android
开发与测试人员。它通过**插件化架构**将 ADB 能力（Shell 终端、实时截图等）解耦为独立可插拔
组件，便于功能拓展与独立维护。

**本期范围（v1）交付两个可用插件：**

1. **ADB Shell 终端插件** — 类终端交互界面，异步执行 `adb shell <cmd>`，增量流式回显 stdout/stderr。
2. **ADB 实时截图插件** — 通过 `adb exec-out screencap -p` 获取画面，支持单次手动截图与定时自动刷新。

**用户画像**：Android 开发者 / 测试工程师，需要在不离开工具的情况下快速发送 shell 命令与查看设备实时画面。

**成功定义**：启动即见可用的插件导航侧栏；两条插件主流程可用且不阻塞 UI 主线程（60 FPS）。

---

## 2. Assumptions（假设，动手前请先看这里）

> 以下是我基于四份文档做的假设推断，如有偏差请在评审时指出。

1. 目标平台为 **桌面端跨平台**（macOS / Windows / Linux），通过 `eframe::run_native` 原生窗口运行。
2. 采用 **Tokio 多线程运行时**（`#[tokio::main]`），后台耗时命令（ADB 进程、图片解码）全部异步化。
3. **设备模式＝单设备（已确认）**：直接对默认连接的 ADB 设备下发命令（`adb shell` / `adb exec-out`）。
   `-s <device_id>` 仅作为输入项预留，本期不生效。
4. **统一 ADB 执行入口**：收敛到 `core::adb::AdbExecutor`（code_design 最新抽象），插件不直接
   `tokio::process::Command` 调用 ADB。
5. **channel 统一采用 `crossbeam_channel`（已确认，code_design 基线）** 替代早期文档中的 `tokio::sync::mpsc`；
   `WorkCraftPlugin` Trait 命名同步采用 code_design 基线，弃用早期 `Plugin` 命名。
6. **配置加载（`config` crate + `workcraft.toml`）本期实现**；**SQLite 持久化本期不实现（已确认）**，
   仅保留 `[app]` / `[log]` 配置结构。
7. 文档中的代码片段为设计参考，最终实现版本号以 `Cargo.toml` 编译通过为准。

---

## 3. Tech Stack（技术栈）

| 类别 | 选型 | 说明 |
| --- | --- | --- |
| 语言/工具链 | Rust `edition 2024` + Cargo | 需较新稳定版工具链 |
| GUI 框架 | `eframe` / `egui` | 官方原生控件，零自定义 CSS |
| 异步运行时 | `tokio`（`rt-multi-thread`、`macros`、`process`、`time`、`sync`） | 后台任务与 UI 解耦 |
| 通道 | `crossbeam-channel` | UI 线程与后台 Task 间传递日志/帧 |
| 图像解码 | `image` | `screencap -p` PNG 字节流 → `egui::ColorImage` |
| 配置 | `config = "0.15"` | 读取/覆盖 `workcraft.toml` |
| 日志 | `tracing` + `tracing-subscriber` | 程序启动与运行日志 |

（SQLite 依赖 `rusqlite` 待 Q2 确认后再引入。）

---

## 4. Commands（命令）

```bash
cargo build                                   # 构建（debug）
cargo run                                     # 运行
cargo test                                    # 运行单元测试
cargo clippy --all-targets -- -D warnings     # 静态检查
cargo fmt --all                               # 格式化（应无 diff）
```

> 运行插件功能需本机已安装并在 `PATH` 中可用的 `adb`，且有至少一台已授权连接的设备。

---

## 5. Project Structure（项目结构）

```
src/
  main.rs                      # 入口：tokio::main + eframe::run_native
  app.rs                       # WorkCraftApp：插件池 + 侧栏导航 + CentralPanel
  config.rs                    # 配置加载（config crate，WORKCRAFT_ 环境变量覆盖）
  core/
    mod.rs
    adb.rs                     # AdbExecutor：统一 ADB 进程执行（exec_out / shell）
  plugins/
    mod.rs                     # WorkCraftPlugin Trait 定义
    adb_shell.rs               # ADB Shell 终端插件
    adb_screencap.rs           # ADB 实时截图插件
docs/                          # 需求与设计文档（已有）
spec.md                        # 本规格文档
```

---

## 6. Code Style（代码风格）

- 命名：模块/结构体 `SnakeCase`（文件名）-> `PascalCase` 结构体；Traits 用 `PascalCase`（`WorkCraftPlugin`）。
- 插件统一实现一个 Trait，接口一致性最高优先级，形如：

```rust
// src/plugins/mod.rs
use eframe::egui;

pub trait WorkCraftPlugin {
    fn title(&self) -> &'static str;
    fn icon(&self) -> &'static str;
    fn poll_updates(&mut self) {}
    fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context);
}

pub mod adb_shell;
pub mod adb_screencap;
```

- UI 尽量使用 `egui` 官方原生控件（`SidePanel`、`CentralPanel`、`ScrollArea`、`Frame::canvas`、
  `DragValue`、`checkbox`、`selectable_label`），不引入自定义样式框架。
- 后台耗时/阻塞逻辑（ADB 命令、PNG 解码）一律 `tokio::spawn` / `spawn_blocking`，禁止在主线程执行。
- 所有必要注释用中文。

---

## 7. Functional Requirements（功能需求汇总）

### 7.1 插件核心（Plugin Core）

- 定义统一 `WorkCraftPlugin` Trait：`title()` / `icon()` / `poll_updates()` / `ui()`。
- 插件池 `Vec<Box<dyn WorkCraftPlugin>>`，`WorkCraftApp` 遍历生成侧栏导航项。
- 侧栏导航项可切换 `active_plugin_index`，仅激活插件调用 `poll_updates()`。

### 7.2 ADB Shell 终端（PF 系列）

| 编号 | 需求 | 验收要点 |
| --- | --- | --- |
| PF-01 | 标准契约 | 实现 `WorkCraftPlugin`，暴露标识/图标/生命周期 |
| PF-02 | 异步执行 | 点击「发送」或 Enter 后 `tokio::spawn` 执行 `adb shell <cmd>`，不阻塞 UI |
| PF-03 | 增量流式回显 | 后台投递 `LogEntry`，`ScrollArea` + `Frame::canvas` 渲染，monospace 字体 |
| PF-04 | 状态联动 | 运行中禁用输入框、按钮切换 `ui.spinner()` |
| PF-05 | 轻量控制 | 「清屏」；日志区 `stick_to_bottom(true)` 自动探底 |
| PF-06 | 空命令拦截 | `trim()` 后为空或运行中则不执行 |

- 支持可选设备序列号输入项 `-s <device_id>`（默认空，单设备模式）。
- 区分日志类型 `LogKind`（`Command`/`Stdout`/`Stderr`/`System`）并做差异化着色。

### 7.3 ADB 实时截图（FR 系列）

| 编号 | 需求 | 验收要点 |
| --- | --- | --- |
| FR-01 | 单次手动截图 | 点击「📸 立即截图」触发一次独立异步截图并刷新画面 |
| FR-02 | 定时自动轮询 | 勾选「🔄 自动刷新」启动 `tokio::time::interval` 循环抓图 |
| FR-03 | 自定义刷新间隔 | `DragValue` 范围 100–5000ms，默认 500ms；变更时重启定时器 |
| FR-04 | 自适应显示 | 按设备宽高比缩放；无画面时显示占位提示 |
| FR-05 | 状态回显 | 显示解析状态、分辨率（`1080x2400`）、耗时（ms） |
| FR-06 | 单任务抢占 | 上一帧未完成则跳过，防 Task 堆积（`MissedTickBehavior::Skip`）|

- 数据流：UI 线程 ← `crossbeam` channel ← 后台 Tokio Task（`AdbExecutor` 执行 + `image` 解码）。

### 7.4 配置与主题（Config & Theme）

- 读取/解析本地 `workcraft.toml`；`WORKCRAFT_` 前缀环境变量可覆盖配置。
- 窗口主题（Dark/Light）与侧栏折叠初始状态可配置。
- 默认配置结构（v1 仅启用 `[app]` 与 `[log]`）：

```toml
[app]
theme = "Dark"               # 默认主题
sidebar_collapsed = false    # 侧边栏初始化状态

[log]
level = "info"               # 日志级别
```

---

## 8. Non-Functional Requirements（非功能需求）

- **极低维护成本**：优先 `egui` 官方原生控件，零自定义样式框架。
- **高响应性**：UI 主线程与后台耗时命令解耦，持续 `request_repaint`；PNG 解码/管道读取全部异步。
- **内存安全/资源释放**：停止自动刷新或切换插件时，通过 channel 控制信号（`AutoCaptureControl::Stop`）
  优雅停止后台循环 Task，避免内存膨胀。
- **安全性**：输入命令做基本清洗，拒绝空命令执行。

---

## 9. Testing Strategy（测试策略）

- 框架：Rust 内置 `#[test]` + `cargo test`（不引入额外测试框架）。
- 单测聚焦**纯逻辑**（不依赖真实 `adb`）：
  - `image` PNG 解码 → `egui::ColorImage` 像素转换。
  - `LogEntry` / `LogKind` 分类与着色映射。
  - `config` 解析（`workcraft.toml` → 结构体）及环境变量覆盖逻辑。
- 依赖真实 ADB 的端到端流程**手动验证**：启动 → 发送 `getprop ro.build.version.release` → 立即截图。
- 覆盖边界：空命令拦截、截图失败（未授权/无设备）时 `status_msg` 正确显示错误。

---

## 10. Boundaries（边界）

- **Always（始终遵守）**：后台耗时逻辑必须异步化；插件必须实现统一 `WorkCraftPlugin` Trait；
  提交前通过 `cargo fmt` + `cargo clippy -D warnings` + `cargo test`。
- **Ask first（先询问）**：新增依赖（如 `rusqlite`）、更改配置 schema、调整主窗口布局/主题默认值、
  新增第 3 个插件。
- **Never（绝不）**：在主线程执行 ADB 命令或图片解码；提交包含密钥/令牌；未经确认删除失败测试；
  在插件内硬编码设备序列号。

---

## 11. Success Criteria（成功标准，可测）

- [ ] `cargo build` 与 `cargo run` 通过，窗口以 960×600（可配置）弹出，侧栏显示两个插件项。
- [ ] 切换到「实时截图」→「立即截图」，有设备时状态显示 `截图成功 (WxH, 耗时 Nms)` 且画面渲染；
      无设备/未授权时显示明确错误信息而非崩溃。
- [ ] 「自动刷新」勾选后以设定间隔持续更新画面；取消勾选后停止，后台无 Task 堆积。
- [ ] Shell 终端发送 `getprop ro.build.version.release`，stdout 逐行回显且滚动到底部。
- [ ] 命令运行期间输入框与按钮被禁用并显示 spinner，结束后恢复。
- [ ] 空命令（仅空格/回车）不触发任何执行。
- [ ] `cargo clippy --all-targets -- -D warnings` 无告警；`cargo test` 全绿。

---

## 12. Decisions（已确认决策）

- **D1 设备模式**：本期严格单设备，直接对默认设备下发命令；`-s <device_id>` 输入项预留但暂不生效。
- **D2 SQLite 范围**：本期不引入 `rusqlite`；只做 `config` 读取（`[app]` / `[log]`）。SQLite 与文件管理插件一并推迟。
- **D3 Trait 命名**：统一 `WorkCraftPlugin`（code_design / prd 基线），弃用早期 `Plugin` 命名。
- **D4 channel 选型**：统一 `crossbeam-channel`（code_design 基线），弃用 `tokio::sync::mpsc`。

> 以上四点均已人工确认，作为实现阶段的硬约束。