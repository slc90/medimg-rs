# 医学影像学习参考

## 官方在线教材

- [ITK Software Guide](https://itk.org/ITKSoftwareGuide/html/)（第四版，HTML 标注 ITK 5.0.0）：[卷一：架构与数据模型](https://itk.org/ITKSoftwareGuide/html/Book1/ITKSoftwareGuide-Book1.html) · [卷二：读写与算法](https://itk.org/ITKSoftwareGuide/html/Book2/ITKSoftwareGuide-Book2.html)。不同版本的代码示例可能有差异。
- [VTK Book](https://book.vtk.org/en/latest/)（第四版在线版）：可视化数据模型、算法与渲染。

## 文件格式

- [ITK MetaIO](https://docs.itk.org/en/latest/learn/metaio.html)：MetaImage 文件头、空间信息与体素数据的存储方式（`.mha`、`.mhd` 和 `.raw`）。
- **方向矩阵要转置吗？** 对照 ITK 5.4 的[读](https://github.com/InsightSoftwareConsortium/ITK/blob/v5.4.0/Modules/IO/Meta/src/itkMetaImageIO.cxx#L394-L404)与[写](https://github.com/InsightSoftwareConsortium/ITK/blob/v5.4.0/Modules/IO/Meta/src/itkMetaImageIO.cxx#L1060-L1066)。文件里每三个数就是一根索引轴的方向，直接交给 `Geometry::new`，别再按 `AnatomicalOrientation` 翻一次。
- **为何别的查看器灰度略不同？** 对比 [DICOM C.11.2](https://dicom.nema.org/medical/dicom/current/output/chtml/part03/sect_C.11.2.html#sect_C.11.2.1.3.2) 的两种线性窗。这里用中心对称的 `LINEAR_EXACT` 方便手算，与默认 `LINEAR` 的半格约定不同。
- **为什么还用 Python？** [样本说明](../datasets/README.md)里用 pydicom 转换单个序列，保留 SimpleITK/GDCM 作为独立对照，避免同一段代码既出题又判卷。只有这份样本保证已转为 HU；[Rust 读取器](../crates/medimg-core/src/mha.rs)不替文件猜单位。

## 按问题查

- **空间与插值**：[SimpleITK 图解](https://simpleitk.readthedocs.io/en/master/fundamentalConcepts.html#resampling)解释为何从目标网格反查源图。对照 [glam](https://docs.rs/glam/0.33.12/glam/) 的矩阵和 [ndarray](https://docs.rs/ndarray/latest/ndarray/) 的数组视图，区分物理方向与内存步幅。
- **表面如何接缝**：[Marching Cubes](https://graphics.stanford.edu/courses/cs348a-21-winter/Papers/Marching_Cubes.pdf) 看边上插值，[Asymptotic Decider](https://graphics.stanford.edu/courses/cs164-10-spring/Handouts/paper_p83-nielson.pdf) 看公共面歧义，[Ho 等，图 1 与 §3.2](https://www.csie.ntu.edu.tw/~cyy/publications/papers/Ho2005CMS.pdf#page=3) 看六面拼环。这里只重建固定网格的二值边界，没引入自适应细分。
- **颜色如何累积**：[VTK 第 7 章](https://book.vtk.org/en/latest/VTKBook/07Chapter7.html#image-order-volume-rendering) 看逐像素射线，[GPU Gems 39](https://developer.nvidia.com/gpugems/gpugems/part-vi-beyond-triangles/chapter-39-volume-rendering-techniques) 看步距与不透明度。没照搬后者的纹理切片法，逐条射线更容易回查。
- **结果如何拿回来**：复用 Bevy 的 [RenderDevice](https://docs.rs/bevy_render/0.20.1/bevy_render/renderer/struct.RenderDevice.html)，不再开第二套设备。用 [wgpu Buffer](https://docs.rs/wgpu/30.0.2/wgpu/struct.Buffer.html) 回读原始浮点值，避免截图量化掩盖偏差。
