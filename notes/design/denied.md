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
- **`set_root` 保持宽松语义，把 `validate_tree_integrity` 的可达性检查降级成 `debug_assert`**
  —— 那等于在 release 里删掉 `reroot_at` 唯一的事后检查，而 reroot 就地改写父链，正是"只在
  release 的大树上才暴露问题"的那类操作。已改成要求无父、否则 `TreeInvariant`。它仍不构成
  "合法树"保证：`detach_node` 之后对分离出来的节点设根，其余节点照样活着且从新根不可达，
  收口是 `remove_node`（`compact()` 只丢软删除的槽，不管这一批）。
- **`TreeSummary` 的表头、TSV 行、KV 行三处字段表合一** —— 合一就得让 `tsv_header()` 从
  `&'static str` 变成 `String`，是公开 API 变更；要保持签名又想单一来源，只能用 `concat!` /
  宏在编译期拼表头。三处重复相邻、加字段时漏一处会被输出测试抓到，先留着。
- **CLI 那 5 种 `to_newick` 写法合成一个 helper** —— 前两种写 `String`、后三种写 `io::Write`，
  而 `String` 不实现 `io::Write`，一个泛型 `W: Write` 盖不住两边，得两个入口
  （`push_newick_line` / `write_newick_line`）。这是两次改动，不是一次清理。
- **`FeatureVector::from` 改名 `new`** —— 它读起来像 `From::from`，但改名是破坏性变更，
  留到下一个大版本。
- **版本号、tag、发布流程、crates.io 文案** —— 由 `cargo release` 与用户统一处理，代码整改不碰。

- **旧 flag 名做隐藏别名（`--mode` / `--op` / `--scan` / eval 的 `--input-format` /
  `to-tex --style` / `comment --comment`）** —— 一律 clean break：`--method`、`--range`、
  `--partition-format` 是唯一拼写，旧名由 clap 报 `unexpected argument`，CHANGELOG 的 Unreleased
  段列"旧 → 新"表。保留别名会让"一个概念一个名字"重新失效（`--scan` 与 `--range` 曾是同一个
  解析器的两套拼写，`--comment` 在 comment 加注释、在 topo 保注释）。长名的同名异义靠这条规则
  与 `docs/cli.md` 的对照表。规则本体见 `cli-args.md` 的 R6。
- **短标志全局一字母一义** —— 不做。约束单位是**一个一级子命令**（`nwk`、`mat`、`clust`、
  `cut`、`eval`）：族内一个字母一个含义，跨族可复用——`nwk` 与 `mat` 是两件工具，不会出现在同一条
  命令行里。族内分配顺序：词首小写 → 词首大写 → 其余空闲字母，**不把任何选项留成长名**（长名再
  让用户手打是另一种代价）。`nwk` 现状：`-s` 给 `--string`，`-S` `--support-as-labels`，
  `-T` `--text`，`-k` `--compact`，`-K` `--comment`（topo），`-e` `--extra-column`，
  `-R` `--remove`，`-N` `--no-default-style`；唯一长名是 `nwk stat --style`（两个取值、有默认）。
  `-l` 单独处理，见上一条。结构性测试 `short_flags_are_unique_within_each_command_family` 按族
  遍历，族内一个字母两个含义即失败。规则本体见 `cli-args.md` 的 R3 / R4 / R5。
- **给 `--rep` / `--same` / `--missing` 加运行时一致性检查** —— 不做。`--rep` 的 `root` 与
  `medoid` 是两个取值域（前者只对带根的层级聚类有意义，后者只对 `k-medoids`），各命令的合法
  组合写进 `docs/cli.md` 的对照表就够了；硬套一条运行期规则会在其它命令上误报。`--same` /
  `--missing` 配 PHYLIP 输入已经由 `libs/matrix.rs::read_named_matrix` 统一 warn（R8），不需要
  每个命令再查一遍。

## necom mat

- **`mat format` 吸收 `to-phylip` / `to-pair`** —— 转换命令的输入端固定才有一对一语义，
  两者各有独立的文档、帮助与测试；真实需求是输入格式覆盖不全，已由 `--input-format pair`
  解决（`mat {compare,format,subset,transform}`、`clust {nj,upgma,hier}`、`cut hybrid` 共用
  `libs/matrix.rs` 的 `read_named_matrix`）。
- **`mat compare` 增加 `--input-format-2`** —— 保持一个全局 `--input-format`，两侧按同一格式解析。
  "一个 PHYLIP 对一个 pair 文件"不是常见场景，第二个开关会显著加宽命令面；真需要时再加。
- **`mat to-pair` / `mat to-phylip` 支持反向输入** —— 同上：转换命令只保留一个方向。

## necom cut

- **统一的 `--method` 开关** —— 方法就是各自的长 flag（`--root-dist`、`--max-clade`、
  `--max-edge`…），`--k` 是整数载荷、不进名称表。`cut scan-*` 输出的 `Group` 列用下划线、
  flag 用连字符，是有意的两套拼写：前者是 `MethodKind` 的名字，后者是 clap 的参数名。
- **`cut::dynamic` 的 `cutere_static` 换 `Vec`** —— 返回值按叶子 id 随机读，且"缺失"与 `0`
  是两种含义，换 `Vec` 要加哨兵；收益不抵可读性。其余 `HashMap<NodeId, _>` 已按 arena 下标
  改成 `Vec<Option<_>>`（数组按 `slot_count()` 开，不是 `len()`：软删的尾部 slot 会越界）。

## necom clust

- **`clust cc` 补 `--rep`** —— `cc` 没有矩阵输入；而且它的既有输出是 `first`，与 `--rep` 的默认
  `medoid` 不一致，加了会改变现有输出。
- **删掉 `clust dbscan` / `clust scan-dbscan` 的 `--eps` 有限性检查** —— 库的 `Dbscan<T: PartialOrd>`
  能比较零，但表达不了 `is_finite`，`--eps inf` 会通过库校验并匹配所有点。这条 CLI 检查是
  库签名装不下的收紧，不是重复校验（另一条同类例外见 `AGENTS.md` 的分层原则）。
- **欧氏平方溢出只 warn、或把中间量升到 f64** —— 平方是就地写回 f32 矩阵的，f64 只让中间量
  不溢出，cast 回 f32 仍是 `inf`，症状一模一样（0 高度 / 边长消失 / 自合并）；warn 之后也没有
  正确的继续方式，那三种症状都不是"精度差一点"。改为入口按方法拒绝，判据与代价见
  `lessons.md` 的 item 37。

## necom eval

- **`eval partition --tree` 支持多树** —— 多树评估需要新的输出格式（每棵树独立一张表？），
  没有需求前维持单树；多棵树用 `eval replicate` 或 `eval compare`。
- **`eval partition` 的手写互斥换 `ArgGroup`** —— clap 4.6.2 的 `help_template.rs` 没有 group
  段落，`usage.rs` 只渲染 `required` 的组，非 required 的组在 `--help` 里一个字都不会多
  （"`ArgGroup` 能让互斥出现在帮助里"是个常见误解）。手写文案一次给全四个选项与冲突数量，
  比 clap 的"两个参数不能一起用"信息量大；换实现还要动 `Targets` 的构造假设。保留手写，
  补一条断言文案的测试（`cli_eval_partition.rs`）。

## necom nwk

- **`nwk condense`** —— 已由 `subtree --condense` 覆盖，不计划独立子命令。替代：`necom nwk subtree --condense`
- **`nwk match` / `ed` / `duration`** —— 来自 `newick_utils` 映射，当前没有明确需求。
- **`colless_yule` / `colless_pda` / `sackin_yule` / `sackin_pda`** —— 标准化统计指标，尚未找到真实使用场景。
- **`inorder` 遍历** —— 仅适用二叉树，`necom` 支持多叉树故不实现。替代：`preorder` / `postorder` / `levelorder`
- **`generate_random_tree`** —— Yule/Coalescent 模型随机树生成，优先级较低。
- **`nwk comment` / `nwk rename` 的批量选择器** —— 功能缺口而非质量债；加一层要连带 help、docs
  与测试面，等实际需求。替代：现有选择器（`--node` / `--lca`）配合管道；`-l` / `-x` /
  `--no-internal` / `--no-leaf` 只有 `nwk` 的其他命令具备，comment 与 rename 没有。
- **`--internal` 作为"选择内部节点"的正向开关** —— 与 `--no-internal` 配成一对看着对称，实际把
  "过滤"和"选择"混进同一组 flag，四种组合里两种无意义。选内部节点已有 `--node` / `-l` / `-x`
  加 `--descendants` 三条路径；`--no-internal` 只做减法，不做加法。
- **重排 `optimal_leaf_order` 的三份 n² 稠密表** —— n=5000 实测 3 分钟 / 250 MB，瓶颈是时间
  而不是内存，只省内存不会让它可用；而 OLO 是全仓最难验证的一段（DP + 回溯 + swap 编码）。
  量级已写进 `--olo` 帮助与 `docs/nwk.md`，真要动就先照那张表定基线。
- **`nwk distance --method pairwise` 预计算根路径** —— 收益是每对 4 个 `BTreeSet` + 2 个 `Vec`
  的常数项，不是复杂度（仍是 `O(m²·depth)`）；真正的 O(1) LCA 要 Euler tour + 稀疏表，属另一个
  决定。单步的 `dist_root` 已降到 `O(n)`。
