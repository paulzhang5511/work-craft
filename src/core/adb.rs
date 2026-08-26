//! 统一的 ADB 进程执行器。
//!
//! 所有插件通过本模块间接调用本地 `adb`，避免各自重复拼装进程命令。
//! 采用单设备模式：不注入 `-s` 参数，直接操作默认连接设备。

/// ADB 命令执行结果。
pub struct AdbOutput {
    /// 标准输出原始字节
    pub stdout: Vec<u8>,
    /// 标准错误原始字节
    pub stderr: Vec<u8>,
    /// 进程退出状态
    pub status: std::process::ExitStatus,
}

impl AdbOutput {
    /// 是否执行成功。
    pub fn success(&self) -> bool {
        self.status.success()
    }
}

/// ADB 统一执行器：封装 `exec-out` 与 `shell` 两条命令路径。
pub struct AdbExecutor;

impl AdbExecutor {
    /// 以 `adb exec-out <args...>` 执行，适合 `screencap -p` 等输出二进制流的场景。
    pub async fn exec_out(args: &[&str]) -> Result<AdbOutput, std::io::Error> {
        Self::run("exec-out", args).await
    }

    /// 以 `adb shell <cmd>` 执行单条 shell 命令。
    pub async fn shell(cmd: &str) -> Result<AdbOutput, std::io::Error> {
        Self::run("shell", &[cmd]).await
    }

    /// 底层命令拼接与执行。
    async fn run(subcmd: &str, args: &[&str]) -> Result<AdbOutput, std::io::Error> {
        let output = tokio::process::Command::new("adb")
            .arg(subcmd)
            .args(args)
            .output()
            .await?;

        Ok(AdbOutput {
            stdout: output.stdout,
            stderr: output.stderr,
            status: output.status,
        })
    }
}
