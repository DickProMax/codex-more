# Codex More

非官方 Windows 实例管理器。它不是 OpenAI 产品，也不受 OpenAI 背书。项目不包含 Codex 客户端。

用于在同一台 Windows 电脑上分隔个人 Codex 桌面实例的数据目录。主实例仅显示状态。请在官方窗口中手动验证隔离账号，不要在另一个窗口更改主实例的登录。独立目录不是 Windows 安全沙箱。

管理器不提供自动换号、额度轮换、自动提交、共享凭据或会话功能。不会读取或复制账号凭据，也不会合并聊天数据库。后台 PowerShell 仅检查本机已注册的 Microsoft Store 应用、签名和进程状态。

## 构建和验证

在 Windows x64 MSVC 开发环境（含 Windows SDK 的 rc.exe）安装 Rust 后：

    cargo build --locked --offline --release
    cargo test --locked --offline

不带参数运行 codex-more.exe 只打开管理器。命令行参数 --check、--roster、--self-test 不启动官方 Codex。实例启动与登录需用户明确操作；双账号登录不属于自动测试范围。

本仓库只含源代码与独立设计的项目图标，不提供官方品牌资源、已编译程序或发行包。
版本约定见 [VERSIONING.md](VERSIONING.md)。
