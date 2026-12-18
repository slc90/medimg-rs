# medimg-rs · prototype

这个分支跑通了[学习路线](learning/ROADMAP.md)的六个阶段。想从一个像素追到原始体素，先试下面的模拟球。想在 `main` 上自己推导，卡住时用 `git show prototype:CURRENT.md` 翻[六个实验和关键取舍](CURRENT.md)。

## 先看一条射线

```sh
cargo run -p medimg-viewer                           # 内置模拟球，无需下载影像
cargo run -p medimg-viewer -- datasets/local/ct.mha  # 本地 CT
```

打开模拟球，按 `6`，把鼠标移到右下图以外，按 `T` 追踪中心像素。再按 `.` 走一步：两步强度都是 920，为什么后一步贡献更小？右侧绿柱是每步贡献 `w`，金线是累计不透明度 `A`。终端里还有每个原始体素的插值权重。

| 在哪里 | 怎么试 |
| --- | --- |
| 三张切片 | 左键联动，滚轮翻层，右键拖动调窗，`1` `2` `3` 切预设。索引从 0 开始，标题层号从 1 开始。 |
| `4` 强度剖面 / `5` 表面 | `M` 叠加掩码，`[` `]` 调阈值，`F` 切换分割前的平滑。表面与切片的交线是金色。 |
| `6` 体绘制 | `←` `→` 调起始强度，`↑` `↓` 调密度，空格改步长，`G` 切 CPU/GPU。悬停后按 `T` 选射线，`,` `.` 逐步看。 |

两种三维视图都可以拖动旋转、滚轮缩放。`R` 重置，`Esc` 退出。

## 复核

```sh
cargo test --workspace                            # 合成数据与手算
cargo test --workspace -- --ignored               # 需要本地 CT
cargo run -p medimg-viewer -- --compare           # 无窗口，逐像素比较 CPU 与 GPU
cargo run -p medimg-viewer -- --compare datasets/local/ct.mha
```

[样本与复现](datasets/README.md) · [教材、论文与源码](learning/references.md)。Rust 读取未压缩、内嵌的三维单通道 `.mha`，查看器假定 LPS 毫米空间，支持换轴和翻转，斜切网格需先重采样。阈值只选出前景，不能据此识别器官。仅供学习。

查看器使用 Bevy 动态链接，调试时 BRP 端口为 `15712` 和 `15713`。只看算法可用 `cargo test -p medimg-core`，不需要 Bevy。
