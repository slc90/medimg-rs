# medimg-rs

medimg-rs 是一个用 Rust 构建的医学影像库。我们从基本原理出发，逐步实现影像数据表示、文件读写、图像处理与可视化，并计划用基于 Bevy 的轻量查看器验证结果。

## 快速开始

安装支持 Rust 2024 Edition 的稳定版 Rust 工具链和 Cargo，在仓库根目录运行：

```sh
# 构建核心库
cargo build

# 运行工作区测试
cargo test --workspace

# 运行实验查看器（目前仅有空入口，运行后直接退出）
cargo run -p medimg-viewer
```
