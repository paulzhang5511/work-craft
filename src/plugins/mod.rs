use eframe::egui;

/// WorkCraft 所有插件必须实现的统一 Trait。
pub trait WorkCraftPlugin {
    /// 插件在侧边栏显示的名称
    fn title(&self) -> &'static str;

    /// 插件图标（Emoji 或图标字体）
    fn icon(&self) -> &'static str;

    /// 增量轮询后台异步事件（每帧由主框架调用），默认空实现
    fn poll_updates(&mut self) {}

    /// 渲染插件主界面
    fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context);
}

pub mod adb_screencap;
pub mod adb_shell;
