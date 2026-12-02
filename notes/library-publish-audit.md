# `crates/necom` 发布前审核

审核对象：`crates/necom`（库 crate），以及它从原单 crate 拆分出来的边界。
审核时间：2026-12-03。快照版本：workspace `0.4.3`。
环境：Windows，cargo / rustc 1.97.1，MSRV 声明 1.89。

审核方式：源码通读 + 实测（`cargo test -p necom`、`cargo doc`、`cargo package`、`cargo tree`、crates.io 名称查询）。本文引用代码统一用「文件 + 符号」，不写行号；文中出现的测试数量、文件数量都是本次运行的快照。

---

## 1. 总体结论

**这个库现在可以发布，但首发前应处理两类问题：**

1. **首发前必修（P0，合规）**：包内没有 `LICENSE`；crate README 与 `docs/library.md` 有两处不实描述，`docs/library.md` 另有一处错误引用。
2. **强烈建议首发前处理（P1）**：库的公开 API 里仍带着 CLI 语义（`"stdin"`/`"stdout"` 哨兵、`build_dispatch`、错误文本里的 `--flag`），以及 `Node` 字段全公开导致的封装缺口。

代码质量本身不是问题：无 `unsafe`、无库内打印、无 `process::exit`；测试与文档覆盖较好；依赖树干净；包能在隔离目录独立编译。**真正要审的是「对外契约」而不是「实现是否正确」**，而这正好是 0.4.3 首发、还没有 semver 包袱的时候，改动成本最低。

`CHANGELOG.md` 的 Unreleased 段明确写了 “The library had never been published”，这句话是本次审核最重要的前提：现在改 API 不欠任何人的兼容性。

---

## 2. 复现证据

以下命令都在仓库根执行；`--offline` 只影响依赖解析，不影响打包/编译结果。

```text
$ cargo test -p necom --offline
test result: ok. 489 passed; 0 failed; 0 ignored
test result: ok. 27 passed; 0 failed   # doctests

$ cargo +1.89 check -p necom --offline
    Finished `dev` profile ...          # MSRV 1.89 成立

$ cargo doc -p necom --no-deps
（无警告、无错误）

$ cargo package -p necom --offline
Packaged 67 files, 853.0KiB (188.6KiB compressed)
Verifying necom v0.4.3 (.../target/package/necom-0.4.3)
Finished `dev` profile ... in 4.54s

$ cargo tree -p necom --depth 1 --offline
anyhow, fixedbitset, indexmap, log, nom, petgraph, rand, regex, wide
（dev: criterion, tempfile）
```

`cargo package --list` 的输出里没有任何 `LICENSE` 条目，只有 `Cargo.toml`、`Cargo.toml.orig`、`Cargo.lock`、`.cargo_vcs_info.json`、`README.md`、`benches/hier_benchmark.rs`、`src/**/*.rs`（含三个 cfg(test) 的 tests 模块）。`docs/`、`notes/`、CLI 代码都没有混进包，这一点是干净的。

crates.io 名称查询（2026-12-03）：

```text
GET https://crates.io/api/v1/crates/necom      -> 404 {"errors":[{"detail":"crate `necom` does not exist"}]}
GET https://crates.io/api/v1/crates/necom-cli  -> 404 {"errors":[{"detail":"crate `necom-cli` does not exist"}]}
```

两个名字都可用。

发布流程实测（拆分后的关键差异）：

```text
$ cargo package -p necom-cli --allow-dirty --offline
error: failed to prepare local package for uploading
  no matching package named `necom` found
  location searched: crates.io index
  required by package `necom-cli v0.4.3`

$ cargo publish --workspace --dry-run --offline
error: attempting to make an HTTP request, but --offline was specified
```

含义：`necom-cli` 不能在 `necom` 上架前单独打包验证，必须用 `cargo publish --workspace`（Cargo 1.90+ 的临时本地 registry 机制），`notes/RELEASING.md` 已经写对了。`--dry-run` 需要访问 crates.io；本次沙箱里 TLS 被拦（`SSL connect error ... SEC_E_NO_CREDENTIALS`），所以完整 verify 只能在本机联网跑。

---

## 3. P0：首发前必修（合规）

### 3.1 包内没有 `LICENSE`

`crates/necom/Cargo.toml` 只声明了 `license = "MIT"`，`LICENSE` 文件在 workspace 根，`cargo package --list` 证明它没有被带进包。`cargo publish` 不会因此失败（`license` 字段已声明，打包也已实测通过），但 MIT 正文要求版权声明与许可文本随副本一起分发（"shall be included in all copies or substantial portions of the Software"），所以这是合规必修项，不是可选的展示优化：发布物里没有许可证正文，crates.io 页面也不会有 license 文件。

建议（任选其一，推荐第一种）：

* 把根 `LICENSE` 复制到 `crates/necom/` 与 `crates/necom-cli/`；
* 或给两个 crate 加 `license-file = "../../LICENSE"`，并实测 `cargo package --list` 确实包含它（Cargo 对包外路径的处理需确认，不确定时选第一种）；
* `benches/` 保留在包内（已决定，见 8.6），不做 `exclude`；**不要**试图把 `src/eval/tests.rs`、`src/pairmat/tests.rs`、`src/phylo/tree/tests.rs` 排出包外——它们在 `/src` 内，`include` 本身排除不掉；用 `!` 取反虽然能排除文件，但父模块的 `#[cfg(test)] mod tests;` 会指向不存在的文件，解包后 `cargo test` 报 `E0583`。注意 `cargo package` 的 verify 只编译库、不编译测试，所以 verify 通过不代表测试模块安全。测试模块应保留。

### 3.2 crate README 与事实不符

`crates/necom/README.md` 开头写：

> This crate contains no `clap` dependency and performs no `stdout` writes, so it can be embedded in other Rust programs. Everything is reachable directly from the crate root.

两处不成立：

* “no stdout writes”：`necom::io::writer` 在参数等于字面量 `"stdout"` 时返回 `io::stdout()`（见 4.1）。库不会主动打印，但公开 API 保留了 stdout 通道，这跟“不写 stdout”是两回事。
* “Everything is reachable directly from the crate root”：`lib.rs` 只 re-export 了 `io::{read_lines, reader, writer}`，其余一律要写 `necom::clust::hier::...` 这样的模块路径。

另外两处模块表（README 的和 `lib.rs` crate 文档里的）都漏了公开的 `io` 模块。（上述描述与模块表已在 `io` 迁移中改正，见 §9。）

`docs/library.md` 开头同样抄了这两句（"No `clap`, no command-line parsing, no `stdout` writes" 与 "Everything lives directly under `necom::`"），它是 mdBook 里读者先看到的那一页，修 README 时要一起改。该页还有一处独立的事实错误：Notes 说 `clust`、`cut`、`eval` 都有 `format` 子模块，但 `cut` 没有 `format` 模块，切分结果的格式化在 `cut::partition` 的 `format_clusters` / `format_scan_rows`。`docs/README.md` 是 `README.md` 的生成物，改完 README 跑 `bash scripts/build-docs.sh`，不要手改。

建议：若 `io` 整体搬走（见 8.4），“no stdout writes”自然成立，但“根上可达一切”必须整句删掉（那时库没有任何根级 re-export）；若保留 `io`，两句改为“取决于调用方传入的路径，库不做隐式 stdin/stdout 解析”“公共 API 以模块路径组织，仅 `io` 的读取辅助在根上 re-export”，模块表补 `io`。（已按“整体搬走”执行。）

### 3.3 顺带说明：为什么 README 的错误值得当 P0

crate 页面的 README 是绝大多数使用者看到的第一份、也可能是唯一一份文档。这类“读起来像承诺、实际不成立”的句子，比缺文档更伤信任；而且它指向的正是 4.1 那个设计问题，修 README 之前最好先把 4.1 的决定做掉。

---

## 4. P1：拆分残留与封装缺口

### 4.1 `"stdin"` / `"stdout"` 哨兵进了公开 API

`io::reader` / `io::writer` 把 CLI 的 `"stdin"` / `"stdout"` 约定写进了库，8 个公开加载器因此都隐性接受 `"stdin"`，`Coordinates::from_path` 的文档还明写这一行为。语义上，用户真有一个叫 `stdin` 的文件就打不开；反过来，把用户输入直接传给 `reader` 可能意外阻塞在终端。它也与 4.2、4.3 一起构成“库在替 CLI 说话”的一组证据。

**结论：整个 `io.rs` 搬到 `crates/necom-cli/src/libs/io.rs`，库只保留 `*_from_reader` 与 Path 入口；首发前完成。**（已于 2026-12-03 实现：库内不再有 `io` 模块，CLI 侧在 `crates/necom-cli/src/libs/io.rs`，验收记录见 §9。）

### 4.2 `build_dispatch`：clap 形状的 11 参公开 API

`necom::cut::build_dispatch` 的文档写：

> Build a `CutDispatch` from raw CLI-style values.
>
> Priority: `dynamic_tree` > `dynamic_hybrid` > standard `method_name`. For standard methods, `val` is the threshold; `leaf_dist_*` methods will compute leaf depth stats from `tree` automatically.

它返回的 `CutDispatch` 枚举，文档是：

> Cut-method dispatch value (clap-free). The caller constructs this from `ArgMatches` and `dispatch_cut` executes the corresponding algorithm.

签名是 `(tree, method_name: Option<&'static str>, val, deep, dynamic_tree, dynamic_hybrid, max_tree_height, deep_split, no_pam_dendro, max_pam_dist, matrix)`，带 `#[allow(clippy::too_many_arguments)]`。它的消费者有两类：CLI 的 `DispatchBuilder`（`crates/necom-cli/src/cmd_necom/cut/mod.rs`），以及库自己的 `cut::scan`——`run_scan` 与私有的 `build_dynamic_tree_dispatch` 都直接调它（`crates/necom/src/cut/scan.rs`）。`Option<&'static str>` 的方法名、`deep` 的默认值、`no_pam_dendro` 这种布尔开关全是 CLI 概念，而库内 `scan` 又靠 `ScanParams.method_name` 把字符串一路传进来，等于库自己也在用 CLI 的值模型。

同一模式的还有 `cut::scan::run_scan`：9 个参数（`tree`、两个 writer、`ScanParams`、`deep`、`max_tree_height`、`deep_split`、`no_pam_dendro`、`max_pam_dist`），同样带 `#[allow(clippy::too_many_arguments)]`，方法开关与默认值都摊在参数表里而不是收进类型化的 options。

更根本的问题是 `necom::cut::Method` 的变体虽然是类型化的（`K(usize)`、`Height(f64)`、`MaxClade(f64)`…），公开入口却仍是字符串：`build_method(name: &str, val: f64, deep: usize, leaf_depths: Option<(f64, f64, f64)>)`，运行时 `bail!("unknown method: {}", name)`；`Method::Inconsistent(f64, usize)` 两个裸参数也无法自解释。

建议：保留 `Method` 的类型化变体（可考虑改名 `CutMethod`，与 `dispatch_cut` 的语义对齐），把 `Inconsistent` 改成具名结构变体 `Inconsistent { depth: usize, threshold: f64 }`，`build_method` 的字符串解析、默认值、clap 参数互斥全部留在 `cmd_necom/cut/`；`CutDispatch` 与 `build_dispatch` 一起搬过去，公开 API 立刻少一个 11 参函数和一个“CLI 专用”枚举。搬之前要先把 `cut::scan` 的入口类型化（`run_scan` 直接收 `Method` 或 `CutDispatch`，而不是 `ScanParams.method_name` 字符串），否则库内还留着调用点——这正是 8.3 要一起决定的事。

代价：`cmd_necom/cut/*` 与 `cut::scan` 要改调用点；库侧的 `start,end,step` 字符串解析（`parse_scan_range*`）也要一并移到 CLI（见 4.3）。

### 4.3 库的错误文本里带 `--flag`

实测命中：

* `cut::scan::parse_scan_range_usize`：4 处错误消息硬编码 `--range`（`format must be start,end,step`、`must be a non-negative integer`、`start must not exceed end`、`step must be positive`），调用方是 `cut scan-simple`、`cut scan-dynamic`。
* `cut::scan::{parse_scan_range, parse_scan_range_named}`：文案本身不写死 flag，但把 flag 名作为参数暴露给库用户（`parse_scan_range` 传 `--range`，`clust/scan_dbscan.rs` 传 `--scan`），仍是 CLI 词汇进了库签名。
* `cut::build_dispatch`：`"--matrix is required for dynamic-hybrid"`。
* `cut::apply_support_filter`：`"--support must be a non-negative finite number, got {}"`。
* `cut::method` 的叶子深度阈值：`"--leaf-dist-max threshold {} exceeds maximum leaf depth {}"`（min/avg 同）。
* `clust::scan_dbscan::EpsCriterion::parse`：doc 直接写 “Parse a criterion name used by the CLI value parser.”，`silhouette` / `max-clusters` / `min-noise` 是 `--opt-eps` 的取值词汇，唯一调用方是 `cmd_necom/clust/scan_dbscan.rs`。
* `pairmat::transform`：`"--normalize requested but no diagonal values found"` 等 3 处 `log::warn!`。

库用户根本不会输入这些 flag。建议：库消息描述语义（“dynamic-hybrid requires a distance matrix”“support filter must be a non-negative finite number”“leaf-distance-max threshold exceeds maximum leaf depth”），flag 名由 CLI 在包装参数时报。`scan` 的 `start,end,step` 字符串解析整体移到 CLI，库只收数值。

### 4.4 `Node` 字段全公开，`get_node_mut` 可让树进入不一致状态

`necom::phylo::node::Node` 的 `id / parent / children / name / length / properties / deleted` 全是 `pub`，而 `Tree` 自己的 `nodes` / `root` 是 `pub(super)`。这说明作者本意是“树负责不变量”，但 `Node` 漏了。加上 `Tree::get_node_mut(&mut self, id) -> Option<&mut Node>`，外部可以：

* 把 `children` 改成不存在的 id 或漏掉某个 child；
* 改 `parent` 造成环；
* 直接置 `deleted = true`，绕过 `remove_node`/`compact` 的记账。

之后 `preorder`、`to_newick`、`get_distance`、`compact` 都可能产出错误结果甚至 panic。另外 `Node::is_leaf` 只是 `children.is_empty()`，一个有残留 children 的“叶子”会被当成内部节点。

最低成本方案（不动解析器内部写入的话）：

1. `get_node_mut` 降为 `pub(crate)`，外部修改走 `Tree` 的方法；
2. `Node` 字段转私有，提供只读访问器 `id()`、`name()`、`parent()`、`children()`、`length()`、`properties()`，写操作只留 `Tree` 侧；
3. 若短期内做不到 2，至少在 `Node` 的文档里写清“直接修改这些字段会使 `Tree` 不变量失效，后果自负”，并在 README 的 Notes 里重复一次。

`NodeId` 目前是 `pub type NodeId = usize`。现在是换成 newtype 的唯一低成本窗口（之后换就是 breaking）。同理，`Node` 建议 `#[non_exhaustive]`（若保留 pub 字段）或保持私有。

### 4.5 `Partition` 的公开字段允许非法状态

`necom::cut::partition::Partition { assignment: HashMap<NodeId, usize>, num_clusters: usize }` 两个字段都 `pub`，没有校验：

* `num_clusters` 与 `assignment` 里的最大值可以不一致；
* 空 cluster、非 1..=k 的编号都能构造出来；
* `get_stats`、`format_clusters`、`format_scan_rows` 会照单全收，输出错位。

而 `Partition` 又是 `eval` 的输入类型，库用户组装它是正常需求。建议：字段私有 + `from_assignment(map)`（内部重算 `num_clusters`）或 `with_clusters` 构造；`#[non_exhaustive]`；补 `#[derive(Debug, Clone)]`——现在它既不能 `{:?}` 也不能 clone，对库用户是明显缺口（同类还有 `Cluster` 已有 Debug/Clone，形成反差）。

### 4.6 矩阵访问的静默越界

* `NamedMatrix::get(row, col)` 越界返回 `0.0`；
* `NamedMatrix::set(row, col, value)` 越界直接 `return`；
* `CondensedMatrix::get` 同样返回 `0.0`。

CLI 里这是“省心”，库里这是“静默错误”。建议保留现有签名（性能/简洁），但：

* 在文档里显式写“越界返回 0.0 / 忽略”；
* 增加 `try_get` / `try_set` 返回 `Option`/`Result`；
* `MatrixView::get` 的 trait 文档写明越界行为由实现决定，并给出推荐值。

### 4.7 路径参数一半 `&str` 一半 `AsRef<Path>`

`&str` 派：`Tree::from_file`、`phylo::tree::io::from_file`、`NamedMatrix::from_relaxed_phylip`、`from_pair_scores`、`ScoringMatrix::from_pair_scores`、`load_feature_vectors`、`io::read_names`、`io::read_replace_tsv`。
`AsRef<Path>` 派：`io::reader`、`io::writer`、`io::read_lines`、`eval::partition::load_partition`、`Coordinates::from_path`。

后果：非 UTF-8 路径在半个 API 上不可用，而另一半可以，用户会踩坑。建议统一为 `impl AsRef<Path>`（CLI 传 `&str` 照样编译）。首发前改，零兼容成本。

### 4.8 公开枚举缺 `#[non_exhaustive]`

`cut::Method`、`cut::CutDispatch`、`cut::RepMode`、`eval::partition::PartitionFormat`、`phylo::tree::ops::AnnotationMode`、`pairmat::output::MatrixFormat`、`phylo::tree::stat::TreeType`、`eval::EvalTarget` 都适合加。现在加只是防止未来加变体时 breaking；不加则 1.0 前每次加变体都是 minor 破坏。

### 4.9 `eval` 根上两个 `davies_bouldin_score`

`eval/mod.rs` 同时 re-export：

* `coordinates::davies_bouldin_score`（名字不变）；
* `distance::davies_bouldin_score as davies_bouldin_distance_score`。

两个公式（坐标版 vs 距离矩阵版）在根上只差一个后缀，很容易调错，而且 `eval::format` 里的映射也要小心。建议距离版在 `distance` 模块里就叫 `davies_bouldin_distance_score`，根上只保留一个短名或两个都带后缀，别让短名有歧义。

### 4.10 `FeatureVector` 缺文档与 `Debug`

`FeatureVector::name()` / `list()` 是公开方法但没有 doc comment；`FeatureVector` 本身只有 `Default, Clone`，没有 `Debug`。开 `missing_docs` 前先补这两行。

### 4.11 `eval` 的编排逻辑在 CLI

`crates/necom-cli/src/cmd_necom/eval/partition.rs` 承担了目标互斥、样本覆盖校验、批量分区对齐、单树约束等逻辑。当前可接受（属于“参数 → 调用 → 输出”的加厚版），但它已接近一条界线：再加 `eval tree` / 更多目标组合，就会违反 AGENTS 的分层原则。建议把“分区 + 目标 → 校验后的 EvalTarget”这段提炼为库里的 `eval::pipeline`（或至少 `eval::validate`），CLI 只做 flag 到参数的映射。

---

## 5. 拆分审核：通过项与残留

### 通过项（拆分确实做到了）

* 库不依赖 `clap` / `rayon` / `crossbeam` / `cmd_lib` / `tempfile`（`cargo tree` 已证）；并行写线程、`spawn_writer_and_pool`、`load_two_sets`、`par_run_pairs` 在 `crates/necom-cli/src/libs/par.rs`。
* 路径工具 `current_exe_string` / `path_to_str` / `absolute_path` 在 CLI；`pl condense` 的上下文在 `cmd_necom/pl/`。
* 库内没有 `println!` / `eprintln!` / `process::exit`（唯一命中是文档注释里的示例）；诊断走 `log`，调用方决定是否装 logger。
* 模块布局已扁平化（`necom::clust::hier`，不再有 `libs::` 层）。
* 两个 crate 共用 workspace 版本；`release.toml` 的 `publish = false` 与 `notes/RELEASING.md` 的 `cargo publish --workspace` 是正确组合。

### 残留（按严重度）

| 残留 | 位置 | 处理 |
| --- | --- | --- |
| stdin/stdout 哨兵 | `io::reader` / `io::writer` / `Coordinates::from_path` 文档 | 整个 `io.rs` 移 CLI（已实现） |
| clap 形状 API | `cut::build_dispatch` / `CutDispatch` | 移 CLI；库改成类型化入口，`Inconsistent` 用具名变体 |
| flag 文案 | `cut::scan`、`cut::build_dispatch`、`apply_support_filter`、`cut::method`、`pairmat::transform` | 改语义文案 |
| 字符串范围解析 | `cut::scan::parse_scan_range*` | 移 CLI |
| 表格格式化 | `clust::format`、`eval::format`、`pairmat::output` | 保留，文档写明为稳定输出契约（已定，见 8.5） |
| eval 编排 | `cmd_necom/eval/partition.rs` | 观察，增长后下沉 |

---

## 6. 公开 API 表面盘点（快照）

公开 API 的条目数量与分类以运行输出为准，这里不复述（见 AGENTS「数字与计数」），本节只记录两类需要决策的清单。

缺 doc comment 的公开项（`RUSTDOCFLAGS="-Wmissing_docs" cargo doc -p necom --no-deps` 会把它们逐条列出），不是「两个访问器」：

* 枚举变体：`clust::hier::Method` 的全部变体、`pairmat::output::MatrixFormat` 的全部变体、`eval::partition::PartitionFormat` 的全部变体；
* 模块声明：`lib.rs` 的 `cut` / `eval` / `linalg`，`cut/mod.rs` 的 `clade` / `dynamic` / `hybrid` / `inconsistent` / `link` / `method` / `partition` / `simple`，`clust/mod.rs` 的 `hier` / `nj` / `upgma`；
* 方法：`FeatureVector::name`、`FeatureVector::list`、`eval::distance::DistanceMatrix::get_distance`。

`pub use` re-export 不触发该 lint。结论：`#![warn(missing_docs)]` 现在还不能开，补完上面列出的各项之前 CI 的 `-D warnings` 会直接变红。

另外 CI 目前没有 `cargo doc` 步骤：即使补完并打开 `#![warn(missing_docs)]`，日常 CI 也不会因缺文档变红。建议 lint job 加一步 `RUSTDOCFLAGS="-D warnings" cargo doc -p necom --no-deps --locked`，与 `-D warnings` 的构建门禁配套。

公开字段全开的类型（列出是为了让人意识到“这些字段一旦发布就是承诺”）：

* `clust::hier::Step`
* `clust::scan_dbscan::ScanRow`
* `cut::dynamic::DynamicTreeOptions`
* `cut::hybrid::HybridOptions`
* `cut::partition::{Partition, Cluster}`
* `cut::scan::ScanParams`
* `eval::pairwise::Metrics`
* `phylo::node::Node`
* `phylo::parser::DetailedError`
* `phylo::taxonomy::TaxonomyTable`
* `phylo::tree::io::visual::VisualProps`
* `phylo::tree::stat::TreeSummary`

其中 `Metrics`、`Step`、`ScanRow`、`TreeSummary` 是数据载体，公开字段合理；`Partition`、`Node`、`HybridOptions`、`ScanParams` 属于“带不变量”的类型，值得按 4.4 / 4.5 收紧。

非测试 `expect()` 出现在 `eval/distance.rs`、`eval/coordinates.rs`、`pairmat/named.rs`、`pairmat/output.rs`、`pairmat/scoring.rs`、`clust/hier.rs`、`cut/simple.rs`，全部用于守护内部不变量（键来自同一 map、长度已校验等），不是对用户输入的断言。逐个看过 `coordinates` / `distance` 的缺样本路径：先返回 `NaN`，不会走到 `expect`。**结论：panic 面很小，但没有 `#![forbid(unsafe_code)]` 与 `#![warn(missing_docs)]` 的显式承诺。**

其他小项：

* 没有 `[package.metadata.docs.rs]`，目前无 feature，不需要。
* 包内带 `benches/hier_benchmark.rs` 与三个 cfg(test) 模块，无害；要压缩体积可 `exclude` 掉 `benches/`，测试模块应保留（见 3.1）。
* `Cargo.lock` 进包对库无影响。
* `necom` 的 `documentation` / `repository` / `homepage` / `keywords` / `categories` 都填了，crates.io 展示没问题。

---

## 7. 发布流程注意点

1. **必须 `cargo publish --workspace`**：`necom-cli` 在 `necom` 上架前无法单独 verify（实测 `no matching package named necom`），官方流程就是 workspace 临时 registry；Cargo 1.90+ 支持，本机 1.97.1 可以。
2. **`--dry-run` 要联网**：沙箱里 TLS 被拦，完整 verify 需在本机跑 `cargo publish --workspace --dry-run`。
3. **首发限流**：crates.io 对新 crate 的限流是一次 burst 5 个、之后每 10 分钟 1 个（以官方 rate-limits 页为准，该页注明策略可能调整）；本 workspace 的 crate 数远小于 burst 额度。`notes/RELEASING.md` 用的是同一说法。
4. **顺序与版本**：两个 crate 共用 `0.4.3`，CLI 的 `necom` 依赖由 `cargo release` 自动改写；不要手工只升一个。
5. **`cargo package -p necom` 需要索引**：不加 `--offline` 会先 `Updating crates.io index`，沙箱里报 `SSL connect error ... SEC_E_NO_CREDENTIALS`；这是环境限制，不是包的问题。

---

## 8. 决策记录

待定：

1. `Node` 字段：**待定**——首发前私有化，还是只降 `get_node_mut` + 文档？（前者干净，改动面覆盖 parser 与 CLI 若干处）
2. `NodeId`：**待定**——是否现在就换 newtype？
3. `cut::scan` 入口：**待定**——库内 `run_scan` 现在直接调 `build_dispatch`，并用 `ScanParams.method_name` 字符串；是否改成类型化 `Method` / `CutDispatch`（连带 `cmd_necom/cut/scan_*` 与 `clust/scan_dbscan`）？

已定：

4. `io` 模块：**已定——整体搬到 CLI（2026-12-03 已实现）**。库只保留 `*_from_reader` 与 Path 入口，CLI 侧在 `crates/necom-cli/src/libs/io.rs` 持有 `"stdin"` / `"stdout"` 哨兵。
5. `clust::format` / `eval::format`：**已定——算库的输出契约**，在模块文档里写成稳定承诺（改列序、列名或格式即 breaking）。
6. `benches/`：**已定——保留在包内**，不加 `exclude`；测试模块同样保留（见 3.1）。

以上六项的处理见 §10.2。

---

## 9. 首发前复查清单

* [ ] `crates/necom/`（和 `necom-cli/`）内放 `LICENSE`，`cargo package --list` 能看到
* [x] crate README 两处不实描述改正；确认模块表不新增 `io` 行（本来就没有，`io` 整体搬走）（已完成）
* [x] `docs/library.md` 两处不实描述与 `cut::format` 错误引用一并改正（已完成）
* [ ] lint job 增加 `RUSTDOCFLAGS="-D warnings" cargo doc -p necom --no-deps --locked`
* [x] `lib.rs` crate 文档模块表不新增 `io`（本来就没有），仅改写开头那句 re-export 描述（已完成）
* [ ] 补全 §6 列出的公开项文档，再加 `#![warn(missing_docs)]` 与 `#![forbid(unsafe_code)]`
* [x] `io` 整体搬到 CLI（已实现，见 8.4）：库补 8 个 `*_from_reader`，CLI 统一 `from_reader(cli_reader(path)?)`，删除 `pub mod io` 与根级 `pub use`
* [ ] 文档写明 `clust::format` / `eval::format` 为稳定输出契约（已定，见 8.5）
* [ ] `Node` 封装决定落地（私有化或降 `get_node_mut` + 文档）
* [ ] `Partition` 字段私有化 + `Debug`/`Clone`
* [ ] 公开枚举加 `#[non_exhaustive]`
* [ ] `&str` 路径参数统一为 `impl AsRef<Path>`
* [ ] `build_dispatch` / `CutDispatch` / scan 字符串解析移 CLI（或明确保留理由）
* [ ] 库错误文本去掉 `--flag`
* [ ] `NamedMatrix` 越界语义写进文档，补 `try_get`
* [ ] `eval::davies_bouldin_score` 命名去歧义
* [ ] `cargo fmt` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo test --workspace` 三清
* [ ] 本机联网跑 `cargo publish --workspace --dry-run`

---

## 10. 复审记录（2026-12-03）

本节记录对修订稿的复核结论。复核发现的文档问题已并入正文（§1、§3.1、§3.2、§4.1、§4.2、§4.3、§4.8、§6、§8、§9、§10.2），此处不再重复。

### 10.1 核对结果

* §6 的缺失文档清单与实测完全一致：`RUSTDOCFLAGS="-W missing_docs" cargo doc -p necom --no-deps` 恰好 31 条，模块、枚举变体、`DistanceMatrix::get_distance`、`FeatureVector::name` / `list` 都与清单一一对应；`pub use` 不触发该 lint 的判断也成立。
* §4.2 引用的 `CutDispatch` 与 `build_dispatch` 文档与源码逐字一致，`#[allow(clippy::too_many_arguments)]` 确实存在。
* §4.2 原写 `build_dispatch` 的唯一消费者是 CLI，实际库内 `cut::scan` 的 `run_scan` 与 `build_dynamic_tree_dispatch` 也在调用它——已更正为“两类消费者”，并把 §8.3 的问法改成“`cut::scan` 入口是否类型化”，因为搬走 `build_dispatch` 前必须先改这个入口。
* §3.1 的 include/exclude 结论成立，实测补充两点：`include = ["/src", "!src/secret.rs"]` 的取反写法能生效；但 `cargo package` 的 verify 只编译库，解包后 `cargo test` 才报 `E0583 file not found for module`，所以 verify 通过不代表测试模块安全。
* `cargo +1.89 check -p necom` 通过，MSRV 声明成立。
* `docs/library.md` 的四个代码示例（解析/查询、`Tree::from_file`、`linkage_inplace` + `to_tree`、`cut::cut` + `get_clusters`）已在独立 crate 里逐个编译运行，输出与注释一致；`crates/necom/README.md` 的示例同样通过。

### 10.2 对 §8 六项的处理

1. `Node` 字段：首发前私有化，配 getter。`get_node_mut` 让外部能改 `parent` / `children` / `deleted`，造出不一致的树，之后 `compact` / `prune` 可能 panic 或产出错树——这是嵌入方最容易踩的坑。做法：字段改 `pub(crate)`，提供 `id()` / `name()` / `name_mut()` / `length()` / `length_mut()` / `parent()` / `children()` / `properties()` / `properties_mut()`，`get_node_mut` 删除或只留受限 setter；parser 与 ops 在 crate 内不受影响，改动主要是 CLI 读字段的少数位置，半天量级。
2. `NodeId` newtype：建议这次不做。所有 API 都以 `&Tree` 为上下文，串号机会有限，而 newtype 要改 parser、ops、CLI、测试的每一处签名与转换；文档写清"`NodeId` 是所属 `Tree` 内部 `Vec` 的下标，离开该 `Tree` 无意义"即可，1.0 再换。
3. CLI 值/字符串解析：建议随 `build_dispatch` 一起迁 CLI。`cut::scan` 的 `parse_scan_range*` 只服务 `start,end,step` 与 `--range` 语法；`clust::scan_dbscan::EpsCriterion::parse` 的 doc 自己写明服务于 CLI value parser。`ScanParams` 的数值字段保留，但 `method_name: Option<&'static str>` 要换成类型化方法（否则库内 `scan` 仍靠字符串调 `build_dispatch`）；`eps_values` 已是数值接口，保留即可。
4. `io` 模块：已整体搬到 CLI（2026-12-03），库不再提供 I/O 公开项。真正的问题不是“库会打印”，而是名为 `stdin` 的真实文件打不开，且 CLI 词汇固化进了首发 API。实现要点：8 个 `*_from_reader`、42 处加载点、46 处 reader/writer 全部迁完，`cargo package` 不再含 `src/io.rs`；去掉哨兵本来就要这批入口，整体搬只多删一个模块。
5. `clust::format` / `eval::format`：已定算输出契约。做法：模块文档写明文本格式是稳定承诺，改列序/列名/分隔符即 breaking；不迁 CLI，库内其它模块也在用，迁走会造成重复。
6. `benches/`：已定保留，不加 `exclude`。压缩包体积（约 188 KiB）不是瓶颈；`criterion` 只在 `[dev-dependencies]`，对下游无影响。
