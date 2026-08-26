//! 配置加载与解析。
//!
//! 启动时读取本地 `workcraft.toml`（可缺失），并允许以 `WORKCRAFT_` 前缀的环境变量覆盖。

use config::{Config, Environment, File};

/// 应用配置。
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// 主题：`"Dark"` 或 `"Light"`
    pub theme: String,
    /// 侧边栏初始是否折叠
    pub sidebar_collapsed: bool,
    /// 日志级别
    pub log_level: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: "Dark".to_string(),
            sidebar_collapsed: false,
            log_level: "info".to_string(),
        }
    }
}

impl AppConfig {
    /// 从文件与环境变量加载配置；任何缺失均回退到默认值，不 panic。
    pub fn load() -> Self {
        let settings = match Config::builder()
            .add_source(File::with_name("workcraft.toml").required(false))
            .add_source(Environment::with_prefix("WORKCRAFT"))
            .build()
        {
            Ok(cfg) => cfg,
            Err(_) => return Self::default(),
        };

        Self {
            theme: settings
                .get_string("app.theme")
                .unwrap_or_else(|_| Self::default().theme),
            sidebar_collapsed: settings
                .get_bool("app.sidebar_collapsed")
                .unwrap_or_else(|_| Self::default().sidebar_collapsed),
            log_level: settings
                .get_string("log.level")
                .unwrap_or_else(|_| Self::default().log_level),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_no_file() {
        let cfg = AppConfig::load();
        assert_eq!(cfg.theme, "Dark");
        assert!(!cfg.sidebar_collapsed);
        assert_eq!(cfg.log_level, "info");
    }
}
