# `necom` 发布前的 API 整改计划

> - 状态：计划已定（2026-12-03）；同日按代码逐条复核，修正了与实现不符的断言和不可达的验收命令（见 §7）
> - 阅读顺序：§2 现状与差距 → §3 批次（做什么）→ §4 决策（为什么这样定）→ §5–§7 验收、边界与修订记录
> - 发布节奏：批次 A、B、C 顺序执行，每批各自收尾、各自发布一次；具体版本号由维护者手动定，本计划不预设
> - 配套：`docs/library.md`、`notes/design/phylo.md`。`notes/api-contracts.md` 已在上一轮收口后删除（628 行过程记录），本计划不依赖它——其中的契约结论已并入 `docs/library.md`

## 1. 目标与范围

一句话：**首发前只做契约收紧与文档补齐，不新增功能**，让库在 crates.io / docs.rs 上「能读、能试、能依赖」。

- 发布对象：`crates/necom`（库）与 `crates/necom-cli`（`necom` 二进制，第一方用户兼 dogfood）。
- 验收方式：批次内跑 §5 的命令门槛（一个批次收尾即可判定），整体另有 dogfood 与外部试用（§5 末尾）。
- 非目标：新算法、新子命令、性能优化、feature 开关、`no_std`、serde。
- 当前判断：底子不差——无 `unsafe`、模块私有化与 `missing_docs` 已做、打包元数据基本齐；差距集中在**错误类型不可匹配**、**少数签名语义模糊**（`get_` 前缀、bool 参数、非确定性容器），以及**文档覆盖不足**。

## 2. 现状对照

### 2.1 已经具备的

- 安全与文档门禁：`crates/necom/src/lib.rs` 的 `#![forbid(unsafe_code)]` 与 `#![warn(missing_docs)]`；crate 根有模块表与可运行示例；`cargo doc` 无断链。
- 命名与互操作：类型 `PascalCase`、函数 `snake_case`；`MatrixFormat`、`PartitionFormat`、`Linkage`、`RepMode` 都有 `name()`、`FromStr`、`Display`。
- 调用者控制：路径参数用 `impl AsRef<Path>`（`Tree::from_file`、`load_feature_vectors`、`load_partition`、`read_taxonomy_from_path`），读写入口用 `Read` / `Write` 泛型。
- 打包：`description`、`repository`、`documentation`、`readme`、`keywords` 齐全；`LICENSE` 与 crate 级 `README` 存在；`cargo package --list` 已实跑核对，列表里没有 `ref/`、`target/`、`.screenshots/` 这些被忽略的目录。
- 依赖面：公开签名只出现 `anyhow`（稳定 1.x）；`petgraph`、`indexmap`、`fixedbitset` 都藏在实现里。
- 已有一个结构化错误：`TreeError` 有 `Display` 与 `std::error::Error`，由 `Tree::from_newick`、`Tree::from_newick_multi`、`phylo::parser::parse_newick` 返回，可被调用方匹配。
- 值类型基础：`ClusterId`、`Split` 已是 newtype（`Split` 内部包 `FixedBitSet`，字段私有，不泄漏到公开签名）；`Tree::strip_topology` 与 `to_svg`（`tree::io` 私有，根上 re-export）已收选项结构体（`StripTopology`、`SvgOptions`），不再铺 bool 参数。

### 2.2 与 Rust API Guidelines 的差距

下表是**当前**状态，批次完成后逐行更新；「通过」项不必再动。

| 条目 | 结论 | 说明 |
| --- | --- | --- |
| C-DEBUG / C-DEBUG-NONEMPTY | 通过 | 7 个类型补齐，`EvalTarget` 为手写实现（持 `&dyn DistanceMatrix`） |
| C-COMMON-TRAITS | 部分 | 值对象普遍 `Clone`/`PartialEq`；`Serialize` 豁免（C-SERDE：用不上就别加） |
| C-CONV-TRAITS | 通过 | 不提供 `From`/`AsRef` 式的转换噪音；值语义清楚 |
| C-SEND-SYNC | 通过 | 公共类型只含标量、`Vec`、`HashMap`/`BTreeMap`、`FixedBitSet`，无 `Rc`/裸指针；`tests/api_assertions.rs` 编译期固定，含补了 `Send + Sync` 超 trait 后的 `EvalTarget` |
| C-GOOD-ERR | 通过 | 库层 `anyhow` 为主；`TreeError` 是唯一需要程序化区分的情形，类型名保留、加 `#[non_exhaustive]`，`from_file` 后可 `downcast_ref` 取回（D5、C4） |
| C-FAILURE | 通过 | 所有返回 `Result` 的公共函数与 trait 方法都有 `# Errors` 段，`clippy::missing_errors_doc` 零告警；实际不可失败者写明原因 |
| C-EXAMPLE | 通过 | 7 个模块各一条模块级示例，关键入口另有函数级示例（§8） |
| C-METADATA | 通过 | `categories` 改为 `science` / `science::bioinformatics` / `algorithms`；docs.rs 元数据仍不加（无 feature，见 C2） |
| C-CRATE-DOC / C-LINK | 通过 | crate 根有模块表与示例；文档内链接可构建 |
| C-CALLER-CONTROL | 通过 | 路径、读写均泛型；不强制调用方构造具体类型 |
| C-NEWTYPE | 通过 | `NodeId` 改成 newtype，与 `ClusterId`/`Split` 一致（D2） |
| C-CUSTOM-TYPE | 通过 | `Weighting`/`SortOrder` 抽出；D7 点名的三处单开关保留 `bool` 并在 doc 首句写明 `true` 的含义。其余公开 `bool` 参数（`find_medoid`、`reroot_at_lca`、`reroot_at_longest_branch`、`annotate_support`、`compute_tree_metrics`、`TransformSpec::with_normalize`）不在本批范围，维持原样 |
| C-NO-OUT | 通过 | 返回 `Option`/`Result`/迭代器或结构体；无输出参数 |
| C-ITER | 通过 | 返回 `Vec` 或映射，调用方自己决定是否再收集；映射统一 `BTreeMap`，迭代顺序确定（D6） |
| C-WORD-ORDER | 通过 | `sort_by_name(tree, SortOrder::Descending)`；`height(tree, Weighting::Weighted)` 同理 |
| C-RELNOTES | 通过 | `CHANGELOG.md` 存在，`cargo release` 维护 |
| C-STABLE | 刻意简化 | 公开依赖只有 `anyhow`；不因「以后可能用」暴露 `serde`/`chrono` |
| C-STRUCT-PRIVATE | 通过 | 公共结构体字段全部私有；`phylo::tree` 的子模块可见性是另一回事（D8） |
| C-SEALED | 未达成（有意） | `pairmat::MatrixView` 公开且未密封，外部可实现；D4 决定保持开放，作为有意偏离记录 |

### 2.3 初始差距清单与批次归口（19 项已全部关闭）

下表是初稿时逐项核出的 19 条差距，最右列是当时的归口批次。三批完成后全部关闭；保留原表作为对照，不在表内逐行删除（关闭结果见 §8）。

| # | 差距 | 证据（文件 + 符号） | 批次 |
| --- | --- | --- | --- |
| 1 | 公共类型缺 `Debug` | `FeatureVector`、`KMedoids`、`ScanRow`、`EpsCriterion`、`TreeDistance`、`CutSpec`、`EvalTarget` | A |
| 2 | `categories` 语义错误 | `crates/necom/Cargo.toml` | A |
| 3 | 错误类型不可穷尽匹配；`from_file` 把错误拼成字符串 | `crates/necom/src/phylo/error.rs`、`phylo/parser.rs`、`phylo/tree/io/newick.rs` | A |
| 4 | 公共路径上的 `expect` | `pairmat::extract_common_lower_triangle`（逻辑上不可达）；`eval/distance.rs` 6 处、`eval/coordinates.rs` 3 处、`cut/simple.rs:160`（三文件均无测试模块）；`clust::hier` 的 NN-chain 不变式 | A |
| 5 | `# Errors` 缺失 | 返回 `anyhow::Result` 的顶层入口 | A |
| 6 | 枚举缺 `#[non_exhaustive]` | `Algorithm`、`ScoreMode`、`ScoreConversion`、`EpsCriterion` | A |
| 7 | `MatrixView` 契约未文档化 | `pairmat::MatrixView` 的 `size`/`get`/`get_or` | A |
| 8 | `tree` 子模块的稳定承诺未写 | `phylo::tree::{ops,query,stat,algo,balance,distance,support,traversal}` | A |
| 9 | `NodeId` 是 `usize` 别名 | `crates/necom/src/phylo/node.rs` 的 `pub type NodeId = usize` | B |
| 10 | 访问器带 `get_` 前缀 | `Tree` 的 16 个 `get_*`、`Node::get_property`、`NamedMatrix::get_names`/`get_diags`/`get_index`，以及 `tree::{query,stat}` 的 14 个 `get_*` 自由函数 | B |
| 11 | bool 参数 | `Tree::get_height`、`Tree::node_distance_in`、`query::get_height`、`stat::diameter`、`algo::sort_by_name`、`algo::ladderize` | B |
| 12 | 返回值用 `HashMap`，迭代顺序不确定 | `Partition::assignment`/`clusters`、`Coordinates::data`、`compute_*`（`compute_avg_clade_distances` 只有 `balance.rs` 一份实现，`stat.rs` 的同名函数是委托，改一处即可） | B |
| 13 | `Vec<&String>` 与 `get_index` | `NamedMatrix::get_names`、`get_index` | B |
| 14 | `# Examples` 缺失 | 模块级公开入口 | B |
| 15 | 无 semver 门禁 | `.github/workflows/build.yml` | C |
| 16 | README 未说明破坏性改动集中在哪个批次窗口 | `README.md` | C |
| 17 | `#[must_use]` 未用 | `linalg::vector_score` 等 | C |
| 18 | 是否需要 `necom::Error` 尚未评估 | 全局 | C（评估） |
| 19 | `tree` 子模块内部 helper 未审计 | `phylo/tree/*` | C |

## 3. 整改批次

### 3.1 批次 A —— 契约收紧（文档为主；`#[non_exhaustive]` 属破坏性改动）

1. **补齐 `Debug`。** 给 7 个类型加 `#[derive(Debug)]`：`FeatureVector`、`KMedoids`、`ScanRow`、`EpsCriterion`、`TreeDistance`、`CutSpec`、`EvalTarget`（后两个是 `#[non_exhaustive]` 枚举，derive 不受影响）。顺带新建 `crates/necom/tests/api_assertions.rs` 写一条「公共类型 `Send + Sync`」的编译断言（C-SEND-SYNC 的验收）——`crates/necom` 当时没有 `tests/` 目录，这是首个集成测试文件。
2. **修正 `categories`。** `crates/necom/Cargo.toml` 改成 `["science", "science::bioinformatics", "algorithms"]`；CLI crate 的 `["command-line-utilities", "science"]` 已正确，不动。
3. **统一错误契约（D5 落地）。** 先修类型丢失：`phylo/tree/io/newick.rs` 的 `from_file` 现在是 `map_err(|e| anyhow!("failed to parse '{}': {}", infile.display(), e))`，把结构化错误格式化成字符串，`downcast_ref` 必然拿不到——改成 `.with_context(|| format!("failed to parse '{}'", infile.display()))`（anyhow 的 downcast 会穿透 `context` 层，1.0.x 的 `context_chain_downcast` 沿链递归查找，已核实源码）。再给 `TreeError` 加 `#[non_exhaustive]`，类型名与 `ParseError` / `LogicError` 两个变体名都保持不动（见 §4.6）。最后 `lib.rs` 增加 Error handling 小节，写明「库层 `anyhow::Result` 为主、解析入口返回 `TreeError`、可用 `downcast_ref` 取回」；`docs/library.md` 同步，并用一条 doctest 钉住 downcast 的用法。
4. **处理公共路径上的 panic。** `pairmat::extract_common_lower_triangle` 里的 `.expect("common name missing in m1")` / `m2` 改成 `bail!`（逻辑上不可达，但公共函数不该带 `expect`）；`eval/distance.rs` 6 处、`eval/coordinates.rs` 3 处、`cut/simple.rs:160` 的 `expect` 一并收成 `bail!` 或改写为不可失败的形式——这三个文件没有 `mod tests`，全部在生产路径上；`clust::hier` 的 NN-chain `expect` 保留，但要在模块 doc 写出「输入矩阵尺寸决定行数，长度不符会在 `CondensedMatrix::from_vec` 先被拒绝」这一前置条件。`phylo/tree/algo.rs:1163` 与 `phylo/tree/distance.rs:203` 在 `#[cfg(test)]` 内，不处理。`ScoringMatrix::set_size` 已是 `anyhow::Result` + `# Errors`，原稿记作 `assert!` / `# Panics` 与代码不符，无需改动。
5. **补 `# Errors`。** 先给每个模块的顶层入口（`clust::{linkage, linkage_with_algo, to_tree, best_eps, scan, cluster_at}`、`cut::cut`、`eval` 的指标函数、`pairmat` 的转换/写盘函数、`phylo` 的解析与树操作）写全；其余 `Result` 函数至少一句「什么情况下返回 `Err`」。
6. **补齐 `#[non_exhaustive]`。** `Algorithm`、`ScoreMode`、`ScoreConversion`、`EpsCriterion` 加上；`TreeError` 在步骤 3 一并处理。注意：给已公开的枚举加 `#[non_exhaustive]` 会让下游的穷尽 `match` 编译失败，是破坏性改动，需在 `CHANGELOG.md` 的 Breaking 段单列。
7. **写清模块契约。** `pairmat::MatrixView` 的 doc 列出实现约定（见 §4.5，并补上「`get` 返回 `None` 的格，`get_or` 只能给默认值」这条自洽性要求）；`phylo::tree` 的模块 doc 列出受支持的子模块与「CLI 深路径是受支持用法」；`Tree::from_file` 的 doc 首句写明「reads every tree」，并说明返回 `Vec<Tree>` 的原因，同时注明错误可 `downcast_ref` 回具体类型。

**验收：** 通过 §5 的硬门槛——含 `cargo package` 的实际打包校验与文件列表人工核对（`--list` 本身只列文件，不作为通过与否的判据）。`CHANGELOG.md` 的 Breaking 段需覆盖：5 个枚举的 `#[non_exhaustive]`（含 `TreeError`）。

### 3.2 批次 B —— API 形状一次改完

1. **`NodeId` 改成 newtype（D2）。** 在 `phylo::node` 里加 `pub struct NodeId(usize)`：`index()` 取原值，`impl From<NodeId> for usize`，不实现 `From<usize>`；构造器 `pub(crate)`；`Tree` 的公开方法、`Node` 的 `id()`/`parent()`/`children()` 全部跟进。`Split` 用的是叶下标（`usize`），不涉及 `NodeId`，不要顺手改。CLI 深路径里只有 `ops::reroot_at_lca` 的 `&BTreeSet<NodeId>` 会直接改签名；`ops::remove_properties_matching`、`stat::duplicate_names`、`stat::has_branch_lengths` 只收 `&Tree`，签名不变，但 CLI 里与节点 id 比较的代码要过一遍。
2. **访问器去掉 `get_` 前缀（D3）。** `Tree`：`get_root`→`root`、`get_node`→`node`、`get_subtree`→`subtree`、`get_path_from_root`→`path_from_root`、`get_common_ancestor`→`common_ancestor`、`get_lca`→`lca`、`get_distance`→`distance`、`get_node_by_name`→`node_by_name`、`get_named_leaves`→`named_leaves`、`get_height`→`height`、`get_leaves`→`leaves`、`get_leaf_names`→`leaf_names`、`get_names`→`names`、`get_name_id`→`name_id`、`get_property_values`→`property_values`、`get_node_with_longest_edge`→`node_with_longest_edge`；`Node::get_property`→`property`；`NamedMatrix`：`get_names`→`names`、`get_diags`→`diags`、`get_index`→`index_of`。**例外：** `MatrixView::get` / `get_or` 是 trait 方法，不改；`NamedMatrix::get_by_name` 保留，与 `get` / `get_or` 对齐（详见 §4.4）。**自由函数同步改**：`phylo::tree::{query, stat}` 里的 14 个 `get_*` 一并去掉前缀（`query::get_lca`→`query::lca`、`stat::get_leaf_names`→`stat::leaf_names`、`stat::get_leaf_depth_stats`→`stat::leaf_depth_stats` 等），否则 D8 承诺的公共模块里会同时存在 `tree.lca()` 与 `query::get_lca()` 两套命名。方法仍然是薄封装，doc 注明两者等价。同步改 `docs/library.md` 与 `docs/*.md` 里的 Rust 示例（help 文本是 CLI 用法，不受影响）。
3. **bool 参数改枚举（D7）。** 在 `phylo::tree` 里加 `pub enum Weighting { Weighted, Unweighted }` 与 `pub enum SortOrder { Ascending, Descending }`；`Tree::height`、`Tree::node_distance_in`、`query::height`、`stat::diameter` 收 `Weighting`（`node_distance_in` 是 `eval::TreeDistance` 正在用的距离入口，`TreeDistance` 内部的 `weighted: bool` 字段随之换成枚举）；`algo::sort_by_name`、`algo::ladderize` 收 `SortOrder`。D7 点名的三处**保留 bool**：`Tree::reroot_at(process_support_values)`、`Tree::replace_annotations(skip_internal, skip_leaf)`、`feature::load_feature_vectors(is_bin)`——都是单个开关，语义由参数名承担，抽枚举只多一个公开类型；改为在 doc 首句写明 `true` 的含义。库里其余公开 `bool` 参数不在本批评估范围内，不改。`Tree::diameter_weighted` / `diameter_unweighted` 已存在，保持。
4. **确定性容器（D6）。** `Partition::assignment` 与 `clusters` 返回 `BTreeMap`；`Coordinates::data` 返回 `&BTreeMap`；`balance`/`stat` 的 `compute_avg_clade_distances`、`compute_node_heights`、`compute_root_distances` 返回 `BTreeMap`（`compute_avg_clade_distances` 只有 `balance.rs` 一份实现，`stat.rs` 的同名函数是委托）；`clusters` 的 `Vec<NodeId>` 按 id 升序。输入侧 `from_assignment(HashMap)`、`Coordinates::new(HashMap)` 不变。
5. **`NamedMatrix::names` 返回 `Vec<&str>`。** 调用方多处要 `&str`，`&String` 只是历史。
6. **补 `# Examples`。** 每个模块至少一条可运行的 doctest；`Tree::from_newick`、`Tree::from_file`、`eval::partition::load_partition`、`clust::linkage` 各一条（矩阵构造的示例落在 `pairmat` 的模块级示例里，CLI 的 `mat` 子命令不在库文档范围内）。纯文档改动，可单独一轮发布（见 §3.4），**不计入 B 的验收范围**。

**验收：** 通过 §5 的硬门槛（第 6 项 `# Examples` 另立一轮）；额外跑 `cargo test --workspace -- --test-threads=1`（与 CI 一致），并重跑 CLI 全部子命令的集成测试。命名验收：`rg 'fn get_' crates/necom/src/` 只应命中白名单三项（`MatrixView::get` / `get_or`、`NamedMatrix::get_by_name`）；`rg '\.get_' crates/ docs/` 同样只应命中这三项。

### 3.3 批次 C —— 基础设施与后续

1. **semver 门禁。** CI 加 `obi1kenobi/cargo-semver-checks-action@v2`，基线取仓库最近一次 tag；先只提示不阻断，等 API 稳定后再改为阻断。
2. **README 与 docs.rs 元数据。** README 加一段说明「破坏性改动只在批次窗口集中发生」；docs.rs 配置暂不加（当前没有 feature，等出现第一个 feature 再补 `[package.metadata.docs.rs]`）。
3. **`#[must_use]`。** 只挑「忽略返回值就是 bug」的：`linalg::vector_score`、`transform` 的纯函数、`Tree` 的路径/距离查询；不加在构造器与写盘函数上。
4. **评估 `necom::Error`。** 如果批次 A 的 `# Errors` 落地后仍需要区分「树 / 矩阵 / 评估」三类失败，再加一个 `#[non_exhaustive]` 的 `necom::Error` 枚举并让顶层入口返回它；否则不做（不为了统一而统一）。
5. **eval 编排层。** `eval::{run_single, run_batch, EvalTarget}` 留在库里，但 doc 明说它们是「编排辅助」，指标函数才是核心；将来若出现第二个消费者再考虑拆 crate。
6. **`tree` 子模块审计。** 逐模块核对 `pub fn` 是否该留在子模块层面（clade/support 的 O(n×m) helper 之类的内部约定），只降不升；`MatrixView` 的密封问题已在 D4 封口，此处不重复。

**验收：** CI 三个平台全绿；semver-checks 阶段的警告逐条过目并记录；发布演练（见 §5）。

### 3.4 发布顺序

- A → B → C 顺序执行；B 的 1–5 项合成一次发，第 6 项（`# Examples`）另起一轮随后的文档发布（不构成破坏）。
- 每批收尾时由维护者手动定版本号；`CHANGELOG.md` 单列 Breaking 段；`crates/necom-cli` 与库同步发版（CLI 依赖路径版本）。
- 任何一批没有通过 §5 的完成判据，就不进下一批；A 与 B 之间不允许混入其他 breaking 改动。

## 4. 已定决策

### 4.1 决策总表

| 决策 | 结论 | 理由 | 落地批次 |
| --- | --- | --- | --- |
| D1 发布节奏 | 三批顺序执行，每批收尾各发一次；版本号由维护者手动定 | 每批只收一类改动，破坏性改动集中在批次窗口里，便于对照 CHANGELOG | 全局 |
| D2 `NodeId` | 用 newtype 包 `usize` | 与 `ClusterId` 对称，杜绝节点 id 与下标混用 | B1 |
| D3 访问器 | 去掉 `get_` 前缀，方法与 `query`/`stat` 的自由函数一起改 | C-GETTER：裸字段风格，与 `Node` 一致；只改方法会留下两套命名 | B2 |
| D4 `MatrixView` | 保持开放，写清契约 | 提前密封伤生态；开放则类不变式必须可文档化 | A7 |
| D5 错误 | `anyhow` 为主，解析入口用 `TreeError`（名字与变体名都不动，只加 `#[non_exhaustive]`） | 满足 AGENTS 的 `anyhow::Result` 约定，同时保留可匹配的解析错误；改名只是换个词，不值一个破坏窗口 | A3 |
| D6 容器 | 返回 `BTreeMap`，`Vec<NodeId>` 按 id 排序 | 输出可复现，diff 稳定 | B4 |
| D7 bool 参数 | 抽 `Weighting` / `SortOrder` 枚举 | 调用点自解释，日后可加模式 | B3 |
| D8 `tree` 子模块 | 保持公开 + 写稳定承诺 + 审计 | CLI 现有深路径是合法用法，先承诺再收口 | A7 / C6 |

### 4.2 D1：三批顺序发布，版本号手动定

**决策：** 批次 A、B、C 顺序推进，每批收尾即发布一次；版本号由维护者手动定，本计划不预设。

执行规则：

- 破坏性改动集中在批次窗口内一次发完，`CHANGELOG.md` 单列 Breaking 段；批次之外的发布不带破坏。
- semver-checks 以仓库最近一次 tag 为基线（§3.3），先只作提示。
- CLI 与库同仓同步发布；批次 B 的改名与签名变化要同步更新 CLI 的导入（`tree` 子模块本身保持公开，不迁路径）。

为什么不一次发完：一次收全部改动会让 A 的文档收尾与 B 的形状改动混在一个窗口里，出问题无法二分定位；逐批发布则每批都能 dogfood 一轮再进下一批。验证方式：每批发版后以最近 tag 为基线跑 semver-checks，确认破坏都在 CHANGELOG 里。

### 4.3 D2：`NodeId` 用 newtype

**决策：** `pub type NodeId = usize` 改为 `pub struct NodeId(usize)`。

- 提供 `index() -> usize`、`impl From<NodeId> for usize`；**不**提供 `From<usize>`，`NodeId` 只能由 `Tree` 的查询方法产生。
- derive `Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash`；构造能力保持 crate 内可见（`pub(crate) fn new`）。
- 成本：树模块内凡是 `Vec`/`HashMap` 的键都要过一遍，CLI 里与 `usize` 的比较/算术要显式 `.index()`；`PartialEq<usize>` 不提供，避免半吊子兼容。
- 验证：`cargo doc` 无警告、CLI 集成测试全绿、任何 `as usize` 强转消失。

### 4.4 D3：访问器统一名词

**决策：** 公共方法与 `phylo::tree::{query, stat}` 的自由函数一起去掉 `get_` 前缀，与 `Node` 的 `id()`/`parent()`/`children()`/`name()` 保持一致。

- 改名清单见 §3.2 第 2 项。方法与自由函数并行保留（`Tree::lca` 与 `query::lca` 是同一算法），doc 注明等价关系。
- 为什么自由函数也要改：D8 已把这两个模块定为受支持的公共 API，只改方法会出现 `tree.lca()` 与 `query::get_lca()` 并存；`Tree` 的方法本身就是这些函数的薄封装，两边命名不一致只增加阅读成本。
- **例外白名单：** `MatrixView::get` / `get_or`（trait 方法，改了要连带所有实现与通用算法，收益为零）；`NamedMatrix::get_by_name`（与 trait 的 `get` / `get_or` 对齐）。
- `NamedMatrix::get_diags() -> Option<&Vec<f32>>` 改名 `diags`，顺带把返回值换成 `Option<&[f32]>`（同一个 breaking 窗口）。
- 验证：方法调用用 `rg '\.get_(root|node|subtree|path_from_root|common_ancestor|lca|distance|node_by_name|named_leaves|height|leaves|leaf_names|names|name_id|property_values|node_with_longest_edge|property)\(' crates/ docs/` 清零；自由函数用 `rg 'fn get_' crates/necom/src/` 复核，只允许命中白名单三项。原稿那条不带 `\.` 的正则会同时命中 `query.rs` / `stat.rs` 的 14 个自由函数，永远清不到零。

### 4.5 D4：`MatrixView` 保持开放并写死契约

**决策：** 不密封 `MatrixView`；用类不变式文档把「实现方必须保证什么」写清。

契约（写进 `pairmat/mod.rs` 的 trait doc）：

- `size()` 是方阵边长；所有索引必须 `< size`，越界不得 panic。
- `get(row, col)` 只报告「该格是否有值」：有值 `Some`，无值 `None`。
- `get_or(row, col)` 不 panic；无权值时返回实现声明的默认值（`ScoringMatrix` 的 `same`/`missing`、`NamedMatrix` 的对角值或 `0.0`）。
- 实现必须自洽：`get` 返回 `None` 的格，`get_or` 只能给默认值，不能凭空造数据。
- 对称性是数据属性，不是 trait 要求；需要对称性的算法自己检查。

### 4.6 D5：库层 `anyhow` 为主，解析入口用结构化错误

**决策：** 维持「绝大多数函数返回 `anyhow::Result`」的现有约定（AGENTS 的硬性要求），只把解析错误结构化。**类型名沿用 `TreeError`，变体名 `ParseError` / `LogicError` 也不动**，本批只加 `#[non_exhaustive]`。

**前置修复（否则整条决策落不了地）：** `phylo/tree/io/newick.rs` 的 `from_file` 现在写的是 `map_err(|e| anyhow!("failed to parse '{}': {}", infile.display(), e))`——把结构化错误压成字符串，类型当场丢失，此后无论怎么 `downcast_ref` 都返回 `None`。必须改成 `.with_context(|| format!("failed to parse '{}'", infile.display()))`。anyhow 的 `downcast_ref` 会穿透 `context` 层（1.0.103 的 `context_chain_downcast` 沿链递归查找，已核实源码），改完才能在 `from_file` 的返回值上匹配到具体类型。

**为什么不再改名：**

- `TreeError` 的覆盖面正好是「树级错误」（解析 + 逻辑），改成 `ParseError` 反而名不副实——它还带 `LogicError` 变体。
- 改名还要处理与 `nom::error::ParseError` 的撞名（`parser.rs` 已 `use` 该 trait，`DetailedError` 正在实现它），整份 parser 都得加别名，纯负担。
- `TreeError::ParseError` 有轻微重复，但不足以换一个破坏窗口；加上 `#[non_exhaustive]` 之后下游本就不能穷尽匹配，后续真要调变体名仍有空间。

**用法：** 需要匹配解析失败的地方（例如批量读 Newick 后按语法错误重试），从 `Tree::from_file` 的 `anyhow::Error` 里 `downcast_ref::<TreeError>()` 取回；`Tree::from_newick` / `parse_newick` 直接返回 `TreeError`。好处是库的公开签名不引入 `thiserror` 式枚举、不加新依赖，同时调用方有明确的匹配出口。

**验证：** crate 文档里的 downcast doctest 跑通（必须在 `from_file` 的返回值上写，不能只测 `from_newick`）；`docs/library.md` 的「the exception: they return `TreeError`」补一段 downcast 示例。

### 4.7 D6：返回确定性容器

**决策：** 公共 API 里「会遍历给用户看」的 map 一律返回 `BTreeMap`，`Vec` 里的节点 id 按升序。

- `Partition::assignment`/`clusters`、`Coordinates::data`、`balance`/`stat` 的 `compute_*` 全部换 `BTreeMap`；`clusters` 的每个 `Vec<NodeId>` 排序后再返回。
- 成本：插入与查找是对数级，这些集合都在几十到几万量级，不在热点路径。
- 验证：输出快照测试不再依赖 hash 迭代顺序；同一输入连续两次运行输出完全一致。

### 4.8 D7：bool 参数抽枚举

**决策：** 表达「单位选择 / 排序方向」的 bool 改成语义枚举；单个开关保留 bool 并写清语义。

- `Weighting { Weighted, Unweighted }`：`Tree::height`、`Tree::node_distance_in`、`query::height`、`stat::diameter`。`node_distance_in` 是距离查询的主力入口（`eval::TreeDistance` 就在用），漏了它等于没做这项，`TreeDistance` 内部的 `weighted: bool` 字段一并换成枚举。
- `SortOrder { Ascending, Descending }`：`algo::sort_by_name`、`algo::ladderize`。
- **D7 点名保留 bool 的三处**（并在 doc 首句写明 `true` 的含义）：`Tree::reroot_at(process_support_values)`、`Tree::replace_annotations(skip_internal, skip_leaf)`、`feature::load_feature_vectors(is_bin)`。理由是这些是单个开关，语义由参数名承担，抽枚举只多一个公开类型、不提高可读性。这只是本批评估过的清单；库里还有 `find_medoid(find_max)`、`reroot_at_lca(lax, process_support)`、`reroot_at_longest_branch(process_support)`、`annotate_support(as_percent, override_root)`、`compute_tree_metrics(include_trivial)`、`TransformSpec::with_normalize(normalize)` 等公开 `bool` 参数，保持原样。`ops::remove_node` 原本的 `recursive` 已在复核中拆掉（见 §8）。
- `Tree::diameter_weighted` / `diameter_unweighted` 已是方法，保持不动；`Tree::diameter()` 本身不带 bool，无需改。
- 验证：CLI 调用点编译通过；按函数名匹配，`rg -n 'height\([^)]*(true|false)\)|diameter\([^)]*(true|false)\)|node_distance_in\([^)]*(true|false)\)|sort_by_name\([^)]*(true|false)\)|ladderize\([^)]*(true|false)\)' crates/` 清零。原稿的 `rg 'true\)|false\)'` 会命中大量无关代码，不能当判据。

### 4.9 D8：`tree` 子模块保持公开并写稳定承诺

**决策：** 不把 `phylo::tree::{ops, query, stat, algo, balance, distance, support, traversal}` 私有化。

- 理由：CLI 正在用 `ops::remove_properties_matching`、`stat::duplicate_names`、`stat::has_branch_lengths`、`ops::reroot_at_lca`、`ops::reroot_at_longest_branch`；库的 `Tree` 方法本身也是这些函数的薄封装，私有化只会把公开面从「模块」挪到「更多方法」。
- 承诺：`tree` 模块 doc 写明这些子模块属于受支持的公共 API；`tree::io` 保持私有 + 根上 re-export 12 个自由函数（`to_dot`/`to_svg`/`to_forest`/`from_file`/`from_reader`/`to_newick`/`to_newick_with_format`/`to_newick_subtree`/`escape_nhx_value`/`compute_scale_bar`/`format_display_text`/`parse_visual_props`）与 3 个类型（`SvgOptions`、`ops::StripTopology`、`ops::AnnotationMode`），与 `Tree` 上的同名方法并存——单棵树用方法、批量与流式用自由函数，doc 里写明分工。D3 改自由函数名时，这 12 个里带 `get_` 的归零，其余不受影响。
- 审计放到批次 C（§3.3 第 6 条），只降不升。

### 4.10 已并入批次的次要项

- `NamedMatrix::names` 返回 `Vec<&str>`（B5），`diags` 返回 `Option<&[f32]>`（B2）。
- `#[must_use]` 只加在 `vector_score` 与纯查询函数上（C3）。
- `Tree::from_file` 的 doc 首句写明「reads every tree」（A7）。
- `eval` 的编排函数留在库里，但定位为「编排辅助」（C5）。

> 维护规则：决策变更时同步改 §3 的对应批次项与 §2.3 的归口，不要只改 §4；§2.3 保留初稿清单，关闭状态记在 §8，新发现的差距追加到表尾。§3 与 §5 的命令保持一致。

## 5. 完成判据

每个批次的硬门槛（全部通过才算完成）。`--allow-dirty` 只在本地有未提交改动时需要，CI 里可去掉：

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p necom
cargo package -p necom --allow-dirty
cargo package -p necom --list --allow-dirty
```

> Windows 上 `RUSTDOCFLAGS` 的写法是 `$env:RUSTDOCFLAGS="-D warnings"; cargo doc --no-deps -p necom`。

`cargo package --list` 只列文件、永远成功，不是判据；判据是两条：① `cargo package`（不带 `--list`）本身打包校验通过——它会把打包后的源码重新编译一遍，元数据或 `include`/`exclude` 写错会在这里失败；② 列表里没有 `ref/`、`.screenshots/`、`target/`、`.idea/`、`.trae/` 这些被 `.gitignore` 忽略的目录。

- 批次 B 额外跑 `cargo test --workspace -- --test-threads=1`（与 CI 一致）。
- 发布演练：`cargo publish --dry-run -p necom`（或 `cargo release --dry-run`）确认打包内容无意外文件、`CHANGELOG.md` 已覆盖本批改动。
- 分两级判据。**批次内**：只跑上面的命令与打包校验，一个批次收尾就能判定。**首发前**（A→C 全部走完再统一判）：dogfood（CLI 全部子命令 + 至少一个真实数据脚本跑通）；doctest 全过（`# Examples` 要能跑，不能是摆设）；外部试用（至少一位非作者用户按 docs 走通「读树 → 建树 → 切树 → 评估」）；semver-checks 以最近 tag 为基线无未记录的破坏；最后回答三个问题——不懂的人能否跑通、API 是否只有一种写法、离线是否零摩擦。

## 6. 明确不做

- 不把 `anyhow` 换成 `thiserror`，也不在库层铺自定义错误枚举（`TreeError` 是唯一例外）。
- 不引入 feature 开关、`no_std`、serde。
- 不建 `necom-types`、`necom-io` 之类的子 crate；拆包不是首发前提。
- 不为兼容旧 API 留 shim 或 `#[deprecated]` 过渡（破坏性改动集中在批次窗口里直接改）。
- 不把 `phylo::tree` 扁平化（D8 已定）。

## 7. 复核修正（2026-12-03）

初稿写定后按代码逐条核对，下面几处与实现不符或不可执行，已并入 §2–§5；此处只留索引，避免同一事实两处维护。

| # | 原稿 | 实际 / 修正 |
| --- | --- | --- |
| 1 | 缺 `Debug` 的是 5 个类型 | 7 个，补 `CutSpec`（`cut/mod.rs:39`）、`EvalTarget`（`eval/mod.rs:51`） |
| 2 | 可从 `Tree::from_file` 的 `anyhow::Error` 里 downcast | 它用 `anyhow!("failed to parse …")` 把错误压成字符串，类型已丢失；须先改 `.with_context`（A3 前置） |
| 3 | `ScoringMatrix::set_size` 有 `assert!` / `# Panics` | 实际是 `anyhow::Result` + `# Errors`（`scoring.rs:122`），无需改动 |
| 4 | 公共路径的 `expect` 只在 `pairmat` 与 `clust::hier` | 另有 `eval/distance.rs` 6 处、`eval/coordinates.rs` 3 处、`cut/simple.rs:160`；`phylo/tree/algo.rs:1163`、`distance.rs:203` 在 `#[cfg(test)]` 内，豁免 |
| 5 | D3 只改方法，验收正则「清零」 | `query`/`stat` 还有 14 个 `get_*` 自由函数，不改就永远清不到零；决策改为一起改，验收命令按 `.get_(…)` 匹配方法调用 |
| 6 | D7 清单五个函数 | 漏了 `Tree::node_distance_in`（`tree/mod.rs:359`），已补；另三处单个开关明确保留 bool |
| 7 | `cargo package --list` 作为门槛 | 它只列文件、永远成功；门槛改为 `cargo package` 实际打包校验 + 列表人工核对 |
| 8 | 配套 `notes/api-contracts.md` | 该文件已在上一轮收口后删除，其结论已并入 `docs/library.md`；改口为不依赖它 |
| 9 | 「无 semver / public-api 门禁」 | 批次 C 只做 semver-checks，措辞改为「无 semver 门禁」 |
| 10 | 结构化错误类型名待定（`ParseError` / 保留 `TreeError`） | 定为保留 `TreeError`，`ParseError` / `LogicError` 变体名也不动，只加 `#[non_exhaustive]`（§4.6）；连带去掉 nom trait 加别名这一步 |
| 11 | 计划里写死了各批次的版本号与 `1.0` 时间表 | 全部删除，版本号由维护者手动定；只保留「三批顺序执行、各自收尾各发一次」的节奏（§3.4、§4.2） |

## 8. 执行记录

### 批次 A（已完成，见提交 `refactor!: tighten the public API contracts`）

七项全部落地：7 个类型补 `Debug`（`EvalTarget` 手写实现，因为持 `&dyn DistanceMatrix`）、`categories`、`TreeError` 加 `#[non_exhaustive]` + `from_file` 改 `.with_context`、`expect` 清理（`eval` 两文件与 `cut::simple` 一并处理）、返回 `Result` 的公共函数与 trait 方法补 `# Errors`（`clippy::missing_errors_doc` 零告警，见 §8 发布前复核）、4 个枚举 `#[non_exhaustive]`、模块契约。新增 `crates/necom/tests/api_assertions.rs` 做 `Send + Sync` 编译断言。

已知例外：`EvalTarget` 不满足 `Sync`（`&dyn DistanceMatrix` 没带 `Sync` 超 trait）。断言文件里记了这个例外，签名是否补 `+ Sync` 留待后续决定。

### 批次 B（已完成，第 1–5 项）

| 项 | 结果 |
| --- | --- |
| D2 `NodeId` newtype | `pub struct NodeId(usize)`，带 `index()`、`From<NodeId> for usize`、`Display`（打印原始下标，保住 `node 5 not found` 这类错误文案）；无 `From<usize>` |
| D3 去 `get_` 前缀 | 16 个 `Tree` 方法、`Node::get_property`、`NamedMatrix` 三个、`query`/`stat` 14 个自由函数全部改名；`rg 'fn get_'` 只剩白名单三项 |
| D7 bool → 枚举 | 新增 `Weighting`、`SortOrder`；`Tree::height`、`node_distance_in`、`query::height`、`stat::diameter`、`algo::sort_by_name`、`algo::ladderize`、`TreeDistance` 内部字段跟进。三处单开关保留 `bool` 并写明 `true` 的含义（其余公开 `bool` 参数未动） |
| D6 确定性容器 | `Partition::{assignment, clusters}`、`Coordinates::data`、三个 `compute_*` 改 `BTreeMap`；输入侧仍收 `HashMap` |
| B5 | `NamedMatrix::names -> Vec<&str>`、`diags -> Option<&[f32]>` |

计划外的连带改动（都属于「同一概念不该有第二套命名」）：

- `TreeComparison::{get_splits, get_splits_with_values}` → `splits` / `splits_with_values`；`DistanceMatrix::get_distance` → `distance`。这两个 trait 是公开的，不改就会在 `rg 'fn get_'` 里留下永久噪音。
- `Tree::get_node_mut`（`pub(crate)`）→ `node_mut`；`pairmat::get_condensed_index`、`algo::get_sort_key` 同理。
- `Weighting::for_tree(&tree)` 取代散落在 `distance.rs`、`TreeDistance::new`、`node_distance` 里的 `has_branch_lengths` 判断。

### 批次 B 第 6 项（`# Examples`，已完成）

7 个模块级示例，各自跑一条 doctest：

| 模块 | 示例内容 |
| --- | --- |
| `clust` | `connected_components` 读 TSV → 两个连通分量 |
| `cut` | `cut_k` 切 Newick → `num_clusters` + 用 `assignment()` 断言 A/B 同簇、C 异簇 |
| `eval` | 两份标签名不同、分组相同的 partition → `ari == 1.0`（标签不变性） |
| `feature` | `load_feature_vectors_from_reader` 解析 TSV |
| `linalg` | `cosine_similarity` / `euclidean_distance`（此前该文件只有函数级示例，无 `//!`） |
| `pairmat` | `CondensedMatrix::from_vec` 对称读取 + `NamedMatrix::from_pair_scores_reader` |
| `phylo` | `from_newick` → `len`、`leaf_names`、`name_id` + `lca` |

函数级改动四处：`Tree::from_newick`（原示例只有 `println!`，改成断言 `TreeError::ParseError`）、`Tree::from_file`（多树文件 + `downcast_ref` 取回 `TreeError`）、`load_partition`（`tempfile` 写 Cluster 格式）、`linkage`（`CondensedMatrix` → steps → `to_tree`）。

连带整理：`lib.rs` 上 `cut` / `eval` / `linalg` 三处 `///` 单行说明删掉——文件内已有 `//!`，两者会被拼成重复段落；`eval` 模块 doc 里的 `([`evaluate`](crate::eval::evaluate))` 去掉显式路径，否则在新位置触发 `rustdoc::redundant_explicit_links`。

后续补齐（B 之后的增量项）：`CondensedMatrix` 原先没有 `impl MatrixView<f32>`，`linkage(&condensed)` 编译不过，只能走 `linkage_inplace`（消费所有权）或包一层 `NamedMatrix`。现已实现该 trait：`size` / `get` / `get_or` 转发到同名固有方法，`get` 未存储的对角读作 `Some(0.0)`，`get_or` 越界回落 `0.0`。trait doc 从「两个实现」改为三个，`CondensedMatrix` 类型 doc 新增 `As a MatrixView` 小节，`linkage` 的示例改成直接借 `CondensedMatrix`（不再绕 `NamedMatrix`），`lib.rs` / 两份 README / `docs/library.md` 的示例同步。`linkage_inplace` 保留，仍是不拷贝的路径。测试：`pairmat::tests::test_condensed_matrix_view_matches_inherent_accessors` 逐格比对 trait 与固有访问器。

### 批次 C（已完成）

| 项 | 结果 |
| --- | --- |
| C1 semver 门禁 | `build.yml` 新增 `semver` job：`fetch-depth: 0`（默认浅克隆没有 tag）→ `git describe --tags --abbrev=0` 取基线 → `obi1kenobi/cargo-semver-checks-action@v2`，参数 `package: necom`、`baseline-rev`、`feature-group: default`（输入名按 `action.yml` 核对过）。`continue-on-error: true`：破坏性批次还在落地、版本由维护者手动定，此时阻断只会挡住自己；API 定稿后删掉这一行即变门禁 |
| C2 README | 新增「Versioning」小节：pre-1.0、破坏性改动集中在发布窗口而非散落在 patch 里、升级前看 `CHANGELOG.md` 的 Breaking 段。docs.rs 元数据按原计划不加（当前没有 feature） |
| C3 `#[must_use]` | 只加在两处「丢掉返回值是静默 bug」的地方：`TransformSpec::with_*` 四个 builder（`with_max_val` / `with_scale` / `with_offset` / `with_normalize`，`self` 进 `Self` 出，`spec.with_scale(2.0);` 是空操作）、`Tree::to_newick*` / `to_dot` / `to_svg` 五个字符串渲染器。原稿点名的 `linalg::vector_score`、`Tree` 的路径/距离查询都返回 `Result`，`Result` 与 `Option` 在 `std` 里已是 `#[must_use]`，再加一遍不产生任何新告警 |
| C4 `necom::Error` | 不加。`TreeError` 已覆盖唯一需要程序化区分的情形（解析 vs I/O，可 `downcast_ref`），其余失败对调用方只有「打印出来」一个用途；引入 `necom::Error` 要改几十个入口的返回类型，换来的只是把 `anyhow` 的字符串分三类。`# Errors` 是文档契约，不是类型契约 |
| C5 eval 编排层 | `eval` 模块 doc 新增「Core metrics vs. orchestration」小节：指标函数是接口，`EvalTarget` / `run_single` / `run_batch` 只是把「哪类输入对应哪组指标 + 表头 + `NA` 渲染」收在一处；要别的输出格式就直接调指标函数，别去后处理这些文本。`run_batch` 补上「一个 group 失败即整体失败，消息带 group 名」 |
| C6 `tree` 子模块审计 | 逐个核 `pub fn` 的调用点：`support::compute_all_bitsets` 只有同模块的 `count_clades` / `annotate_support` 在用，降为 `pub(crate)`；`query::count_descendants` 只被自己的测试调用，但它是合法的「子树节点数」查询，删掉就变成死代码，保留公开并在 doc 写明「每次调用重建计数」；其余（`ops` / `query` / `stat` / `algo` / `balance` / `distance` / `support` / `traversal`）都有库内或 CLI 调用点，保留 |

顺带收掉批次 B 遗留的 `EvalTarget` 例外：给 `DistanceMatrix` 加 `Send + Sync` 超 trait（两个实现都是纯数据，天然满足），`&dyn DistanceMatrix` 随之可跨线程，`tests/api_assertions.rs` 里 `EvalTarget<'static>` 进入断言清单，文件头那段「无法列入」的说明改写。这是给公开 trait 加约束，属破坏性改动，已进 `CHANGELOG.md` 的 Breaking 段。

### 发布前复核（2026-12-03，第二轮）

以本计划为基准，把三批的每一项与验收命令对代码重跑了一遍。多数声明成立，**两处与「已完成」不符**，已修：

| 复核项 | 实际状态 | 处理 |
| --- | --- | --- |
| `# Errors` 覆盖 | `clippy -W clippy::missing_errors_doc` 报 29 处：`phylo/cmp.rs` 的 `TreeComparison` 5 个方法、`Tree` 24 个方法（`set_node_name` … `to_forest`、`from_reader`）。这些函数只有散文一句（"Bails when…"）或完全没有说明，与 §2.2 的「138 个补 `# Errors`」不符 | 逐个补 `# Errors`，内容按实现里的 `bail!` 条件写（`replace_annotations`、`remove_degree_two_nodes` 实际不可失败，写明原因）。重跑 lint 归零 |
| 三处保留 bool 的语义 | `feature::load_feature_vectors{,_from_reader}` 已写 `is_bin` 的 `true` 含义；`Tree::reroot_at` 只说 "optionally shifting"，`Tree::replace_annotations` 对 `skip_internal` / `skip_leaf` 一字未提 | 补两个方法的参数语义；`replace_annotations` 同时写明「匹配不到的名字跳过、重名只改第一个」 |

复核为真的项（抽查 → 逐条过，均与代码一致）：7 个类型 `Debug`（`EvalTarget` 手写）、`categories`、`TreeError` `#[non_exhaustive]` + `from_file` 的 `.with_context`、`expect` 清理（生产路径只剩 `clust/hier.rs` 的 3 处 NN-chain，模块 doc 有前置条件）、本批新增的 4 个枚举 `#[non_exhaustive]`、`NodeId` newtype（无 `From<usize>`）、`fn get_` 只剩 `get` / `get_or` / `get_by_name`、`BTreeMap` 五处、`names -> Vec<&str>` / `diags -> Option<&[f32]>`、`Weighting` / `SortOrder` 及其调用点、7 个模块级示例 + 4 个函数级示例、`MatrixView` 契约（含自洽性条款与三个实现）、`tree` 八个子模块的稳定承诺、semver job（`baseline-rev` / `feature-group` / `continue-on-error`）、README 的 Versioning 段、9 处 `#[must_use]`（4 个 builder + 5 个渲染器）、eval 的「Core metrics vs. orchestration」、`compute_all_bitsets` 降 `pub(crate)` 与 `count_descendants` 保留说明、`api_assertions.rs` 的 43 个断言（含 `EvalTarget<'static>`）、`CondensedMatrix` 的 `MatrixView` 实现。

文档侧同步修正：C-FAILURE 判据从「138 个」改成 `clippy::missing_errors_doc` 零告警（原数字与代码对不上，也不再依赖易漂移的计数）；C3 的「五个 builder」改为四个；§2.3 保留初稿清单、不再逐行删除；§3.1 的「目前没有 `tests/`」改为历史时态；§3.2 的 `mat` 措辞改为「矩阵构造示例落在 `pairmat`」。`CHANGELOG.md` 的枚举措辞改为 "Five more enums are `#[non_exhaustive]`"，避免读成库里只有五个（该措辞在后来的压缩中又改写为「所有公开枚举」，见下）。

复核命令：

```
cargo clippy -p necom --lib -- -W clippy::missing_errors_doc   # 0 warnings
rg 'fn get_' crates/necom/src/                                  # 仅 get / get_or / get_by_name
rg '\.get_' crates/ docs/                                       # 仅上述三项的方法调用
```

### 三批之后的硬门槛（本机实跑，2026-12-03）

`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace -- --test-threads=1`、`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p necom`、`cargo package -p necom`（69 个文件，含重新编译校验）、`cargo package -p necom --list` 里没有 `ref/` `target/` `.screenshots/` `.idea/` `.trae/`、`cargo publish --dry-run -p necom` 全部通过。

Windows 上 `TEMP` / `TMP` 必须传 Windows 路径（`cygpath -w`），否则 `tempfile` 回落到 `%LOCALAPPDATA%\Temp` 并因权限被拒，表现为几十个测试同时失败——不是代码问题。

剩下的是发布动作本身，由维护者做：定版本号 → `CHANGELOG.md` 的 `Unreleased` 段落位 → `cargo release` → 外部试用（§5 的「首发前」判据）。`CondensedMatrix` 的 `impl MatrixView<f32>` 已补，见上文批次 B 的「后续补齐」一段，不再有待定项。

`Unreleased` 一段原为 278 行的逐项 API diff，已压到 90 行：破坏性条目只写「移了哪一类名字 + 一两个例子」，实现细节、文件路径、依赖包清单删除；0.1.0–0.4.3 的历史记录不动。维持这个粒度作为后续每一版的标准。

### 维护者复核后的补正（2026-12-03）

对维护者这一轮改动逐条核对，结论与处理：

- **成立**：`Weighting` / `SortOrder` 补 `#[non_exhaustive]`（至此 18 个公开枚举 + 8 个 option/result 结构体，共 26 个类型都带该属性，且没有遗漏的公开枚举）；`Partition::clusters` 的「两级有序」doc（实现按 `BTreeMap<NodeId, _>` 迭代，成员天然升序）；`CondensedMatrix::get_or` 写成 `CondensedMatrix::get(self, ..)`（固有方法优先本已如此，写明后不依赖这条消解规则）；`MatrixView::get` 的「已定义但未存储」措辞；`algo` 的 `order` 参数名；CLI 测试改用 `tempfile` 临时目录（原先写 `tests/cut/` 会污染工作树，并行跑时同名文件互相覆盖）。
- **顺带删掉**：`crates/necom-cli/tests/cut/avg_test.nwk`、`scan_stats.tsv` 是旧写法留在仓库里的产物，改完后已无引用。
- **改了我自己的三处过度声明**：CHANGELOG 里 "the cut and render option structs" 漏了 `Metrics` / `TransformSpec` / `VectorScoreSpec` / `StripTopology`，改成按「全部公开枚举 + 8 个 option/result 结构体」表述；两份 README 的 Versioning 说 CHANGELOG「names the affected types, functions, and enum variants」，压缩后只是分类举例，改为 "says which names moved"；`docs/README.md` 的 `CHANGELOG.md` 是死链（`docs/` 下没有该文件），改成 GitHub 绝对地址。
- **改掉**：`ops::remove_node(tree, id, recursive)` 与 `Tree::remove_node` 同名不同义（前者传 `false` 会留下无父的子节点）。`recursive` 参数去掉，`ops::remove_node` 只保留「删整棵子树」；另一分支改为 `pub(crate) fn remove_keeping_children`，与本来就是 `pub(crate)` 的 `Tree::remove_node_keeping_children` 对齐。同一操作不再有两个名字、两种语义。

## 附录 外部依据

| 来源 | 用途 |
| --- | --- |
| [Rust API Guidelines checklist](https://rust-lang.github.io/api-guidelines/checklist.html) | §2.2 的条目标尺 |
| [Cargo Book：manifest](https://doc.rust-lang.org/cargo/reference/manifest.html) | `keywords`/`categories` 的约束（≤5 个、须在 crates.io 类目表内） |
| [crates.io category_slugs](https://crates.io/api/v1/category_slugs) | 校验 `science`、`science::bioinformatics`、`algorithms` 的合法写法 |
| [docs.rs metadata](https://docs.rs/about/metadata) | `[package.metadata.docs.rs]` 的字段与默认构建参数 |
| [cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks) | 批次 C 的 baseline 检查方式（Action `@v2`） |
| [anyhow::Error::downcast](https://docs.rs/anyhow/latest/anyhow/struct.Error.html#method.downcast) | D5 的 `downcast_ref` 用法；注意它会穿透 `context` 层，但穿不透 `anyhow!("{}", e)` 式的字符串化 |
