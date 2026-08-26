# Implementation Plan: WorkCraft — Modular ADB Toolkit (v1)

> 配套规格见 [spec.md](./spec.md)。本计划遵循 spec 已确认的四条硬约束：
> D1 单设备、D2 本期不做 SQLite、D3 用 `WorkCraftPlugin` Trait、D4 用 `crossbeam-channel`。

## Overview

将 WorkCraft 从「Hello world 骨架」建成一款可运行的 eframe 插件化 ADB 工具，交付两个插件：
ADB Shell 终端与 ADB 实时截图，外加配置加载与主题切换。

## Architecture Decisions

- **插件契约先行**：先落地 `WorkCraftPlugin` Trait 与 `AdbExecutor` 统一执行入口，再实现插件，避免两个插件各自重复 ADB 调用逻辑。
- **统一 ADB 执行器**：`core::adb::AdbExecutor` 封装 `adb shell` / `adb exec-out`，插件只依赖它，不直接 `tokio::process::Command`。
- **异步 + crossbeam 通道**：后台 Task（`tokio::spawn` / `spawn_blocking`）经 `crossbeam_channel::unbounded` 回传日志/帧，UI 主线程 `poll_updates()` 每帧 `try_recv` 增量消费。
- **配置层独立**：`config.rs` 仅负责读取 `workcraft.toml`（`config = "0.15"`）+ `WORKCRAFT_` 环境变量覆盖，与 UI/插件解耦。

## Dependency Graph

```
Cargo.toml + 模块骨架
      │
      ├── WorkCraftPlugin Trait (plugins/mod.rs) ──┐
      │                                            │
      ├── AdbExecutor (core/adb.rs) ───────────────┼──> AdbShellPlugin ──┐
      │                                            │                    │
      └── Config (config.rs) ──────────────────────┼──> AdbScreencapPlugin ─┐
                                                   │                       │
                                                   └───────────────────────┤
                                                                           v
                                                        WorkCraftApp (app.rs) ──> main.rs
```

实现顺序自底向上：骨架 → Trait/AdbExecutor/Config（可并行）→ 两个插件 → App 组装 → 入口。

## Task List

### Phase 1: Foundation（骨架与可复用基座）

- [x] **Task 1: 工程骨架与依赖声明**
- [x] **Task 2: `WorkCraftPlugin` Trait 定义**
- [x] **Task 3: `AdbExecutor` 统一 ADB 执行器**
- [x] **Task 4: 配置加载（`config.rs`）**

### Checkpoint: Foundation

- [x] `cargo build` 通过，无错误
- [x] 模块结构 `main.rs / app.rs / config.rs / core/adb.rs / plugins/{mod,adb_shell,adb_screencap}.rs` 已建立

### Phase 2: 核心插件

- [x] **Task 5: `AdbShellPlugin` ADB Shell 终端**
- [x] **Task 6: `AdbScreencapPlugin` ADB 实时截图**

### Checkpoint: Core Features

- [x] `cargo build` 通过
- [x] 两个插件均实现 `WorkCraftPlugin` 且可独立实例化

### Phase 3: 组装与打磨

- [x] **Task 7: `WorkCraftApp` 插件调度与主入口**
- [x] **Task 8: 主题切换、配置接入与收尾校验**

### Checkpoint: Complete

- [x] `cargo run` 弹出 960×600 窗口，侧栏显示两个插件项
- [x] `cargo clippy --all-targets -- -D warnings` 无告警；`cargo test` 全绿；`cargo fmt --all` 无 diff
- [x] 满足 spec「成功标准」全部条目

---

## Task 1: 工程骨架与依赖声明

**Description:** 在 `Cargo.toml` 声明全部依赖，建立模块文件骨架，让 `cargo build` 空跑通过。

**Acceptance criteria:**
- [ ] `Cargo.toml` 声明 `eframe`/`egui`、`tokio`（`rt-multi-thread`、`macros`、`process`、`time`、`sync`）、`crossbeam-channel`、`image`、`config = "0.15"`、`tracing`、`tracing-subscriber`
- [ ] `src/` 下建立 `main.rs`、`app.rs`、`config.rs`、`core/mod.rs`、`core/adb.rs`、`plugins/mod.rs`、`plugins/adb_shell.rs`、`plugins/adb_screencap.rs` 空模块
- [ ] `main.rs` 以 `mod` 声明全部模块并保留可编译的最小 `main()`，`cargo build` 通过

**Verification:**
- [ ] `cargo build` 成功
- [ ] `cargo check` 成功

**Dependencies:** None

**Files likely touched:**
- `Cargo.toml`
- `src/main.rs`
- `src/app.rs`, `src/config.rs`, `src/core/mod.rs`, `src/core/adb.rs`, `src/plugins/mod.rs`, `src/plugins/adb_shell.rs`, `src/plugins/adb_screencap.rs`

**Estimated scope:** Medium (7 个空文件 + 1 依赖清单)

---

## Task 2: `WorkCraftPlugin` Trait 定义

**Description:** 在 `plugins/mod.rs` 定义统一插件契约，含 `title()`/`icon()`/`poll_updates()`/`ui()` 四个接口。

**Acceptance criteria:**
- [ ] Trait 命名为 `WorkCraftPlugin`，方法签名与 [spec.md](./spec.md)「代码风格」一致
- [ ] `poll_updates()` 提供默认空实现（`{}`），`ui()` 为必实现
- [ ] `mod adb_shell;` / `mod adb_screencap;` 已声明

**Verification:**
- [ ] `cargo build` 通过

**Dependencies:** Task 1

**Files likely touched:**
- `src/plugins/mod.rs`

**Estimated scope:** XS

---

## Task 3: `AdbExecutor` 统一 ADB 执行器

**Description:** 在 `core/adb.rs` 封装 ADB 进程调用，提供 `exec_out()`（用于截图 `exec-out`）与 `shell()`（用于 Shell 命令）两个异步方法。

**Acceptance criteria:**
- [ ] `exec_out(args)` 与 `shell(cmd)` 返回 `stdout`/`stderr`/`status`，错误以 `Result` 上抛
- [ ] 底层用 `tokio::process::Command` 异步执行，不阻塞
- [ ] 单设备模式：不注入 `-s` 参数

**Verification:**
- [ ] `cargo build` 通过
- [ ] 单测：命令拼装逻辑（参数拼接正确、不含空参数）

**Dependencies:** Task 1

**Files likely touched:**
- `src/core/adb.rs`
- `src/core/mod.rs`

**Estimated scope:** S

---

## Task 4: 配置加载（`config.rs`）

**Description:** 用 `config = "0.15"` 读取 `workcraft.toml`，支持 `WORKCRAFT_` 环境变量覆盖，提供 `theme`、`sidebar_collapsed`、`log.level`。

**Acceptance criteria:**
- [ ] 定义 `AppConfig` 结构体，含 `theme` / `sidebar_collapsed` / `log.level`，并提供默认值（`Dark` / `false` / `info`）
- [ ] 缺省文件时回退默认值，不 panic
- [ ] `WORKCRAFT_` 前缀环境变量可覆盖配置

**Verification:**
- [ ] `cargo test` 中配置解析/覆盖单测通过
- [ ] `cargo build` 通过

**Dependencies:** Task 1

**Files likely touched:**
- `src/config.rs`

**Estimated scope:** S

---

## Task 5: `AdbShellPlugin` ADB Shell 终端

**Description:** 实现 Shell 终端插件：异步执行 `adb shell <cmd>`，`crossbeam` 通道回传 `LogEntry`，`poll_updates` 消费并增量渲染。

**Acceptance criteria:**
- [ ] 实现 `WorkCraftPlugin`，`title` 返回 "ADB Shell"、`icon` 返回 "🐚"
- [ ] 定义 `LogKind`（Command/Stdout/Stderr/System）与 `LogEntry`，差异化着色（stderr 红、command 加粗、system 斜体）
- [ ] 点击「发送」或 Enter 触发 `tokio::spawn` 调 `AdbExecutor::shell()`；空命令/m 运行中拦截
- [ ] 运行中禁用输入框、按钮显示 `ui.spinner()`；日志区 `stick_to_bottom(true)`；「清屏」清空日志
- [ ] 经 `crossbeam_channel` 而非 `tokio::sync::mpsc`

**Verification:**
- [ ] `cargo build` 通过
- [ ] 单测：空命令拦截、`LogKind` 映射
- [ ] 手动：`getprop ro.build.version.release` 逐行回显并滚动到底

**Dependencies:** Task 2, Task 3

**Files likely touched:**
- `src/plugins/adb_shell.rs`

**Estimated scope:** M

---

## Task 6: `AdbScreencapPlugin` ADB 实时截图

**Description:** 实现截图插件：`adb exec-out screencap -p` 获取 PNG，`image` 解码成 `egui::ColorImage` 纹理；支持手动与定时自动刷新。

**Acceptance criteria:**
- [ ] 实现 `WorkCraftPlugin`，`title` 返回 "实时截图"、`icon` 返回 "📱"
- [ ] 定义 `FramePayload` / `AutoCaptureControl`，`crossbeam` 通道回传帧与控制信号
- [ ] 「📸 立即截图」单次异步抓图；「🔄 自动刷新」启动 `tokio::time::interval` 循环（`MissedTickBehavior::Skip`）
- [ ] 间隔 `DragValue` 范围 100–5000ms 默认 500ms，变更时重启定时器
- [ ] PNG 解码走 `spawn_blocking`；PNG → `egui::ColorImage` 转纹理；自适应缩放显示，无画面时显示占位提示
- [ ] 状态栏回显分辨率/耗时，错误时显示错误信息而非崩溃

**Verification:**
- [ ] `cargo build` 通过
- [ ] 单测：PNG 解码 → 像素转换逻辑
- [ ] 手动：立即截图出画面；自动刷新持续更新；取消勾选后停止

**Dependencies:** Task 2, Task 3

**Files likely touched:**
- `src/plugins/adb_screencap.rs`

**Estimated scope:** M

---

## Task 7: `WorkCraftApp` 插件调度与主入口

**Description:** 实现 `WorkCraftApp`：插件池 `Vec<Box<dyn WorkCraftPlugin>>`，侧栏遍历导航、`active_plugin_index` 切换、`CentralPanel` 渲染激活插件；`main.rs` 初始化 eframe + tracing + Tokio。

**Acceptance criteria:**
- [ ] `WorkCraftApp` 内含两个插件实例，默认激活索引 0
- [ ] `SidePanel::left` 遍历插件池生成 `selectable_label` 导航项
- [ ] 每帧仅对激活插件调用 `poll_updates()`，`CentralPanel` 渲染其 `ui()`
- [ ] `main.rs` 使用 `#[tokio::main]`，`tracing_subscriber::fmt::init()`，窗口 960×600、标题 "WorkCraft - Modular ADB Toolkit"

**Verification:**
- [ ] `cargo run` 成功弹出窗口，侧栏显示两个插件项
- [ ] 切换插件，内容区随之切换

**Dependencies:** Task 5, Task 6, Task 4

**Files likely touched:**
- `src/app.rs`
- `src/main.rs`

**Estimated scope:** M

---

## Task 8: 主题切换、配置接入与收尾校验

**Description:** 接入配置（窗口主题、侧栏初始折叠状态），顶部栏提供 Dark/Light 切换，完成代码质量收尾。

**Acceptance criteria:**
- [ ] 启动时读取 `workcraft.toml` 应用 `theme` 与 `sidebar_collapsed`
- [ ] 界面提供 Dark/Light 原生主题切换控件，切换即时生效
- [ ] `cargo fmt --all` 无 diff；`cargo clippy --all-targets -- -D warnings` 无告警；`cargo test` 全绿
- [ ] 满足 [spec.md](./spec.md)「成功标准」全部条目

**Verification:**
- [ ] `cargo fmt --all -- --check` 通过
- [ ] `cargo clippy --all-targets -- -D warnings` 通过
- [ ] `cargo test` 全绿
- [ ] 手动：切换主题即时生效；重启后配置持久生效

**Dependencies:** Task 7

**Files likely touched:**
- `src/app.rs`
- `src/config.rs`

**Estimated scope:** S

---

## Risks and Mitigations

| Risk | Impact | Mitigation |
|------|--------|------------|
| `image` PNG 解码在主线程卡顿 | High | 强制 `tokio::task::spawn_blocking` 解码，验收点覆盖 |
| 后台 Task 堆积（截图慢） | Med | `MissedTickBehavior::Skip` + 单任务抢占标志，验收点覆盖 |
| eframe/egui 与 tokio 版本兼容问题 | Med | Task 1 先锁定依赖并 `cargo build` 早验证，fail fast |
| 无 adb 设备/未授权导致运行报错 | Med | 两插件错误分支显示明确 `status_msg`，验收手测覆盖 |
| 配置缺失/格式错误 panic | Low | Task 4 回退默认值，单测覆盖 |

## Open Questions

- 无（全部关键分歧已于 spec 阶段确认）。

## Parallelization Opportunities

- **可并行**：Task 2 / Task 3 / Task 4 三者互不依赖，可在 Foundation 阶段并行推进。
- **必须串行**：Task 5、Task 6 依赖 Trait 与 AdbExecutor；Task 7 依赖两插件；Task 8 依赖 Task 7。