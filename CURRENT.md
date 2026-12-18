# 六个可以重做的实验

每次只挑一题。在 `prototype` 根目录用 `cargo run --example grid` 跑第一个例子，换名字就能跑其他例子。在 `main` 上用 `git show d2a43cb` 看第一步，其他提交号也标在标题旁。

## 01 · 第 11 个数在哪里？ `d2a43cb`

跑 [grid](crates/medimg-core/examples/grid.rs)。在 3 × 2 × 2 的数组里，索引 `(1,1,1)` 的偏移是 `1 + 3 × (1 + 2 × 1) = 10`，值为 110。转过轴后，它在 `(7,22,35)` mm。用 `Vec<T>` 而非 `ndarray`，让步幅看得见；坐标变换交给独立的 `glam`，核心库不引入 Bevy。

## 02 · 球还是圆的，方向就对吗？ `485b01d`

看[模拟球](crates/medimg-core/src/phantom.rs)的中心轴位。左边的小点在患者右侧（R），左右翻反时它会跑到另一边，对称的球却看不出来。冠状位向下一格跨 3 mm，向右一格跨 1 mm；按像素数直接画，球会变扁。

## 03 · 亮度变了，CT 值呢？ `6dd79b2` · `2a9c2ee`

打开 [RIDER](datasets/README.md)，按 `1`、`2`。中心灰度从 247 变成 128，仍是 50 HU。三视图只共享一个体素索引，灰度最后才算。选单文件 `.mha`，先排除外部路径和解压的干扰；`LOCAL` 行换行后不能再跳空白，首字节可能就是 `0x0A`。

## 04 · 平滑后为什么少了 47 mL？ `5a840ab` · `af1c5bc`

模拟球按 `M` 再按 `F`。半径 45 mm，理论 381.70 mL；阈值固定为 150 时，计数体积从 381.21 降到 333.99 mL。边缘混入背景，而且平滑半径是**一格**，各轴跨的毫米数不同。[measure](crates/medimg-core/examples/measure.rs) 还能对比先插值还是先分割。标签用最近邻，别用 `floor(x+0.5)`：略小于半格的数加完可能正好变成 1。

## 05 · 直径 90 mm，为什么量到 93？ `bcff21e`

跑 [surface](crates/medimg-core/examples/surface.rs)。层距 3 mm 时包围盒为 91 × 91 × 93 mm。球面采样点也算前景，边界落在相邻中心的中点，两端各多半格。二值 Marching Cubes 在棋盘格面上分开对角前景；非平面环直接连成扇形会翻面，所以只选朝外剖分。网格包围的体积与计数体积不同。

## 06 · 两次都采到 920，贡献一样吗？ `cafbdb0` · `de13c5c`

按 [README](README.md) 追中心射线。第 43 步结束时累计不透明度 `A ≈ 0.4463`，第 44 步只能贡献 `(1 − A) × 0.363646 ≈ 0.2014`。十字指向本步插值权重最大的原始体素，和射线贡献 `w` 是两回事。[ray](crates/medimg-core/examples/ray.rs) 换了视角，能看到亮斑边缘如何混入邻点。

为逐步对照，[CPU](crates/medimg-core/src/ray.rs) 和 [WGSL](app/src/volume.wgsl) 都显式插值，再按实际步长合成。GPU 同步读回方便查错，但会等显卡；`--compare` 比较量化前的线性 RGBA，任一通道差超过 `0.25/255` 即失败。
