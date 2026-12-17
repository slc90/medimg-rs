# medimg-rs

medimg-rs 是一个用 Rust 构建的医学影像库。我们从基本原理出发，逐步实现影像数据表示、文件读写、图像处理与可视化，并计划用基于 Bevy 的轻量查看器验证结果。

## 快速开始

安装最新稳定版 Rust 工具链和 Cargo，在仓库根目录运行：

```sh
# 构建核心库
cargo build

# 运行工作区测试
cargo test --workspace

# 打开实验查看器的空窗口
cargo run -p medimg-viewer
```

查看器默认启用 Bevy 动态链接。调试时，BRP 的主世界和渲染世界分别使用本机端口 `15712` 和 `15713`。
