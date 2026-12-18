# 一组能核对的 CT

[RIDER Lung CT v3](https://www.cancerimagingarchive.net/collection/rider-lung-ct/) 的这组胸部 CT 只有 49 层。层间距 5 mm，层内间距 0.519531 mm，正好能暴露把体素当立方体的错误。影像只放在 `datasets/local/`，不提交。

**来源**：Zhao, B., Schwartz, L. H., Kris, M. G., & Riely, G. J. (2015). *Coffee-break lung CT collection with scan images reconstructed at multiple imaging parameters* (Version 3) [Dataset]. The Cancer Imaging Archive. [DOI: 10.7937/k9/tcia.2015.u1x8a5nr](https://doi.org/10.7937/k9/tcia.2015.u1x8a5nr) · [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)。

TCIA 已[去标识化](https://www.cancerimagingarchive.net/submission-and-de-identification-overview/)，49 层均标记 `PatientIdentityRemoved=YES`。遵守[使用要求](https://www.cancerimagingarchive.net/data-usage-policies-and-restrictions/)，保留署名和改动说明，不尝试关联身份。

## 复现

从仓库根目录下载[单个序列，约 14 MB](https://services.cancerimagingarchive.net/nbia-api/services/v1/getImage?SeriesInstanceUID=1.3.6.1.4.1.14519.5.2.1.225437654119160983232862425601233799969) 到 `datasets/local/rider-ct.zip`，不必下载整个集合。已有 `ct.mha` 可以直接跑 Rust 测试。

```sh
uv run --no-project --with pydicom==3.0.2 datasets/prepare_ct.py
uv run --no-project --with SimpleITK==2.6.0 datasets/verify_ct.py  # 可选：从原始 DICOM 独立重建
cargo test -p medimg-core --test rider -- --ignored
```

**层序反了**：这组数据的实例号从 49 到 1 才是物理 Z 升序。脚本校验这批文件后按位置排序，减去 1024 转为 HU，写成小端 `MET_SHORT`，不重采样、不复制患者标签。不能把这个排序和截距套到任意 DICOM 上。

`ct.mha` SHA-256：`741bdd31364ce15aadad9b9211f67d1971e6e115ac3f641e7a2d4e5532941504`。先用 GDCM 对照原始序列和 MHA，再用 [Rust 验证](../crates/medimg-core/tests/rider.rs)逐个核对 12,845,056 个采样值。中心 `(256,256,24)` 应为 50 HU，约 `(-0.70, 0, -90)` mm。

也看过 [Slicer CTChest](https://discourse.slicer.org/t/origin-of-ct-chest-sample-data/37731) 和 [NSCLC-Radiomics](https://www.cancerimagingarchive.net/collection/nsclc-radiomics/)。前者难追溯到具体采集来源，后者有非商业限制，未下载。
