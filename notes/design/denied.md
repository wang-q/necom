# necom 已决策不实现的功能

本文件集中记录经过评估后**明确拒绝**的功能清单。新增拒绝条目请直接追加到对应命令的 section，
并说明拒绝理由与替代方案（如果有）。

> 不包含的内容：未来工作计划中**尚未决策**的功能（见 `eval-planned.md`、`eval-boot.md`）、
> 以及仍在"规划中"的候选功能（见 `clust-impl.md` Phase 3/4 等）。

## necom nwk

| 功能 | 拒绝理由 | 替代 |
|---|---|---|
| `nwk condense` | 已由 `subtree --condense` 覆盖 | `necom nwk subtree --condense` |
| `nwk match` / `ed` / `duration` | 来自 `newick_utils` 映射，当前无明确需求 | — |
| `colless_yule` / `colless_pda` / `sackin_yule` / `sackin_pda` | 标准化统计指标，尚未找到真实使用场景 | — |
| `inorder` 遍历 | 仅适用二叉树，`necom` 支持多叉树故不实现 | `preorder` / `postorder` / `levelorder` |
| `generate_random_tree` | Yule/Coalescent 模型随机树生成，优先级较低 | — |
