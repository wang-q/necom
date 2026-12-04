# necom 已决策不做的事

本文件集中记录经过评估后**明确不做**的东西：拒绝的功能、拒绝的统一开关，以及看起来像重复实现、
但特意保留的两份代码。条目按命令族分组，跨命令的决策放「通用」。

新增条目直接追加到对应 section，写清理由与替代方案（如果有）。

> 不包含：尚未决策的未来工作（见 `eval-planned.md`、`eval-boot.md`）、以及仍在"规划中"的
> 候选功能（见 `clust-impl.md` Phase 3/4）。提新功能、或想"顺手合并两处相似代码"之前，
> 先扫一遍这里。

## 通用

- **给单个缺口新增子命令** —— 优先给现有命令加可选参数，命令面保持稳定：`mat` 的输入格式覆盖
  用 `--input-format`、`cut scan-*` 的输出用 `-o`、`pl condense` 的 map 路径用 `--map-out`。
  确实需要新命令时按 `AGENTS.md` 的「新增子命令」流程走。
- **给 `NamedMatrix::set` / `set_diags` 加非有限校验** —— 构造契约允许任意 `f32`（`mat transform`
  的 NaN 传播是已文档化的行为）；拒绝放在**读入侧**（PHYLIP、`NamedMatrix` / `ScoringMatrix` 的
  pair-scores）：文件是用户数据，NaN 混进去会伪装成正常距离。库内矩阵仍然可以含非有限值。
- **两套 UPGMA 合并，或把 `clust upgma` 并进 `clust hier`** —— 独立命令的用途是教学对照：
  让用户直接拿 `upgma` 与 `nj` 比。合集会改动这条命令的数值输出。
- **`cut::RepMode` 与 `clust::FlatRepMode` 合成一个枚举** —— 扁平聚类没有树，`Root` 成员无意义；
  合成还会造出 `clust → cut` 的反向依赖。
- **`clust::format_flat_clusters` 与 `cut::format_clusters` 合一** —— 只共享"把代表成员挪到首列"
  那几行，操作的数据类型不同（扁平簇 vs 带树的 `Cluster`），未到三次。
- **`pairmat::format_score_table` 复用 `eval::format::format_metrics_row`** —— 前者收 `f32`
  （为保持 `mat compare` 输出逐字节不变），后者收 `Option<f64>`；更要紧的是 `eval::distance`
  已经依赖 `pairmat`，反向复用会成环。两套"非有限写 `NA`、有限 `{:.6}`"的标量规则并存是有意的。
  `pairmat::write_pair_row` 收 `&mut String` 而不返回 `String`，同理（`mat from-vector` 的热路径）。
- **`eval::ensure_aligned` 与 `evaluate` 的内联对齐检查合并** —— 消息与排序策略不同
  （一个按 `HashMap` 迭代序取前几个，一个先排序），合并要先改用户可见文案与两条测试断言。
- **`linalg` 七个函数改返回 `Result`** —— doc 已写明调用方责任；改签名会把错误处理推进
  `feature` / `eval` 的热路径。
- **`phylo::tree::io::util` 的 `compute_heights` 与 `stat` 的节点高度合并** —— 前者单位是边数
  （布局用），后者是距离高度，不是同一个函数。
- **`nwk` 的节点选择器下沉到库** —— 输入是 `ArgMatches`，五个命令对"没给选择器"有五种策略；
  触发条件写在 `AGENTS.md` 的分层原则里。
- **版本号、tag、发布流程、crates.io 文案** —— 由 `cargo release` 与用户统一处理，代码整改不碰。

## necom mat

- **`mat format` 吸收 `to-phylip` / `to-pair`** —— 转换命令的输入端固定才有一对一语义，
  两者各有独立的文档、帮助与测试；真实需求是输入格式覆盖不全，已由
  `mat {compare,format,subset}` 的 `--input-format pair` 解决。
- **`mat compare` 增加 `--input-format-2`** —— 保持一个全局 `--input-format`，两侧按同一格式解析。
  "一个 PHYLIP 对一个 pair 文件"不是常见场景，第二个开关会显著加宽命令面；真需要时再加。
- **`mat to-pair` / `mat to-phylip` 支持反向输入** —— 同上：转换命令只保留一个方向。

## necom cut

- **统一的 `--method` 开关** —— 方法就是各自的长 flag（`--root-dist`、`--max-clade`、
  `--max-edge`…），`--k` 是整数载荷、不进名称表。`cut scan-*` 输出的 `Group` 列用下划线、
  flag 用连字符，是有意的两套拼写：前者是 `MethodKind` 的名字，后者是 clap 的参数名。

## necom clust

- **`clust cc` 补 `--rep`** —— `cc` 没有矩阵输入；而且它的既有输出是 `first`，与 `--rep` 的默认
  `medoid` 不一致，加了会改变现有输出。
- **删掉 `clust dbscan` / `clust scan-dbscan` 的 `--eps` 有限性检查** —— 库的 `Dbscan<T: PartialOrd>`
  能比较零，但表达不了 `is_finite`，`--eps inf` 会通过库校验并匹配所有点。这条 CLI 检查是
  库签名装不下的收紧，不是重复校验（另一条同类例外见 `AGENTS.md` 的分层原则）。

## necom eval

- **`eval partition --tree` 支持多树** —— 多树评估需要新的输出格式（每棵树独立一张表？），
  没有需求前维持单树；多棵树用 `eval replicate` 或 `eval compare`。

## necom nwk

- **`nwk condense`** —— 已由 `subtree --condense` 覆盖，不计划独立子命令。替代：`necom nwk subtree --condense`
- **`nwk match` / `ed` / `duration`** —— 来自 `newick_utils` 映射，当前没有明确需求。
- **`colless_yule` / `colless_pda` / `sackin_yule` / `sackin_pda`** —— 标准化统计指标，尚未找到真实使用场景。
- **`inorder` 遍历** —— 仅适用二叉树，`necom` 支持多叉树故不实现。替代：`preorder` / `postorder` / `levelorder`
- **`generate_random_tree`** —— Yule/Coalescent 模型随机树生成，优先级较低。
- **`nwk comment` / `nwk rename` 的批量选择器** —— 功能缺口而非质量债；加一层要连带 help、docs
  与测试面，等实际需求。替代：现有选择器（`--node` / `-l` / `-x` / `--internal` / `--leaf`）配合管道。
