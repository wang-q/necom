# notes/design 索引

本目录存放 necom 项目的开发者设计文档（中文）。

## 已冻结

已实现 / 已决策，改代码时需同步更新。

- **[phylo.md](phylo.md)** — `libs/phylo` 架构规范：Arena (vector-backed) 数据结构、模块边界、遍历/查询/距离/拓扑比较的算法约定。
- **[clust-impl.md](clust-impl.md)** — `libs/clust` 实现分析：三种内存布局策略、NN-chain vs Primitive 算法、Ward/Centroid 平方距离优化、In-place 接口。
- **[nwk-planned.md](nwk-planned.md)** — 已决策不实现的功能清单（冻结决策日志，避免未来反复讨论）。

## 草稿

未实现，未来启动时以它们为起点。

- **[eval-planned.md](eval-planned.md)** — `necom eval tree` 设计稿：Phase 1/2/3 完整设计（几何核心 → 分类学扩展 → 参考树对比），Phase 4 为未来方向。
- **[eval-boot.md](eval-boot.md)** — `necom eval boot` 设计稿：pvclust 风格多尺度 bootstrap p-value（BP/AU/SI）。
