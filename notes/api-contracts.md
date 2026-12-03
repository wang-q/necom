# 首发前的 API 契约收敛

> 本文是 `notes/api-review.md` 的续篇，并已把那一篇里尚未落地的条目合并进来
> （2026-12-03）。已落地的条目不再保留：它们要么已被 `CHANGELOG.md` 记录，要么已是代码现状。
> 上一批把风格、命名、校验下沉、可见性骨架统一完；这一批动的是**值语义**：
> 一个概念只允许一种表示，缺失不许伪装成合法值。

## 0. 五条不变式

1. **查询用 `Option`，校验用 `Result`。** `Option` 表示"这个问题没有答案"（越界、缺失、
   退化），`Result` 表示"调用方给了不可能的输入"（负阈值、长度不符、样本集不一致）。
2. **不许哨兵。** `0.0` 表示"没有距离"、`NaN` 表示"算不出来"、`0` 表示"未分配"、
   `1e10` 表示"无穷大"——这四类哨兵在本批全部从公共 API 消失，改为 `Option` 或专用类型。
   调用方自己声明的语义值（`ScoringMatrix` 的 `missing`）不算哨兵，但必须走显式命名的方法（§2.4）。
3. **同一个概念只有一个名字。** `get` / `try_get` 并存、`Vec<String>` 与 `Vec<&str>` 并存、
   `usize` 既当索引又当簇号，都要收敛。
4. **顺序是数据的一部分。** `get_leaves` 返回逆文档序是因为实现用栈；这不是文档没写清楚，
   而是数据模型错了。本批把顺序钉成"Newick 里的从左到右"。
5. **一处 panic 都算缺陷。** 公共函数遇到越界/未初始化只允许返回 `Option` 或 `Err`。
   `debug_assert!` 只允许出现在"文档已声明前置条件"的数值内核里（§9），且不得是唯一校验。

## 1. 决定总表

| 项 | 现状 | 目标 | 破坏面 |
| --- | --- | --- | --- |
| 矩阵读取 | `get -> f32`（越界 `0.0`）、`NamedMatrix` 另有 `try_get` | 只有 `get -> Option<f32>` | 大：所有取矩阵值的调用点 |
| 矩阵写入 | `set` 越界/对角静默丢弃 | `set -> Result<()>` | 中 |
| `ScoringMatrix` | `get -> T` 用 `same`/`missing` 填默认值、`set_size` 用 `assert!` | `get -> Option<T>` + `get_or`、`set_size -> Result` | 中 |
| `MatrixView` | `get -> T`，隐含"索引合法" | `get -> Option<T>`；不引入 unchecked 版本（§2.5） | 中：`clust` 泛型入口 |
| 评估缺失 | `f64::NAN`、`f64::INFINITY`、`DB_INFINITY_PROXY = 1e10` | 指标返回 `Option<f64>`，`Metrics` 全 `Option` | 大 |
| 样本集严格性 | `evaluate` 静默取交集（空交集已改成全 `NaN`） | `evaluate -> Result<Metrics>` 默认严格，`evaluate_overlap` 保留交集语义 | 中 |
| 簇标识 | `HashMap<NodeId, usize>`，`0` 是哨兵 | `ClusterId` newtype + `ClusterId::UNASSIGNED` | 中 |
| 叶名与顺序 | 逆文档序，四个入口四种返回类型 | 文档序，`Vec<Option<&str>>` / `Vec<&str>` | 中 |
| 失败语义 | `()` / `bool` / `Result` 三种并存 | 变更一律 `Result`，查不到一律 `Option` | 中 |
| 签名形状 | 4 个相邻 `bool`、裸 `f64` 三元组、`&str` 当枚举 | options 结构体 + 枚举 | 中 |
| 子模块可见性 | `clust` / `cut` 的子模块与根 re-export 并存 | 子模块私有，根为唯一路径（`phylo` 例外，见 §8） | 大 |

## 2. 矩阵：读取必须能说"没有"

`crates/necom/src/pairmat/condensed.rs`、`named.rs`、`scoring.rs`、`mod.rs`。

**现状（逐条核对过）**

* `CondensedMatrix::get` 越界返回 `0.0`，`row == col` 也返回 `0.0`；`set` 越界与对角
  都是静默 `return`，两处 doc 都写明了。
* `NamedMatrix::get` 越界 `0.0`；`row == col` 时若 `diags` 存在返回 `diags[row]`，否则落到
  `CondensedMatrix::get` 得 `0.0`。`try_get` 是"先查边界再调 `get`"，与 `get` 语义重叠。
* `NamedMatrix::index` 返回 `usize`；`row == col` 时 `get_condensed_index` 里的
  `debug_assert!(row < col)` 会在 debug 下 panic，release 下算出一个错索引。
* `ScoringMatrix::get` 返回 `T`：未设 size 时按 `max_index + 1` 推断；越界与"未显式存储"
  都返回 `same` / `missing` 的默认值（`T: Default + Copy`）。
* `ScoringMatrix::set_size` 用 `assert!`（doc 有 `# Panics`），与
  `CondensedMatrix::from_vec` 的 `anyhow::Result` 形成两种失败风格。
* `CondensedMatrix::data_mut` 公开，`clust/hier.rs` 有两处直接遍历它写值；
  `pairmat::get_condensed_index` 也公开。两者让"`set` 是唯一写入口"不成立。

**目标签名**

```rust
// condensed.rs
impl CondensedMatrix {
    /// `None` when either index is out of bounds; `Some(0.0)` on the diagonal.
    pub fn get(&self, row: usize, col: usize) -> Option<f32>;
    pub fn set(&mut self, row: usize, col: usize, value: f32) -> anyhow::Result<()>;
}

// named.rs
impl NamedMatrix {
    pub fn get(&self, row: usize, col: usize) -> Option<f32>; // try_get 删除
    pub fn set(&mut self, row: usize, col: usize, value: f32) -> anyhow::Result<()>;
    pub fn index(&self, row: usize, col: usize) -> Option<usize>; // row == col → None
}

// scoring.rs
impl<T: Copy + Default> ScoringMatrix<T> {
    pub fn get(&self, row: usize, col: usize) -> Option<T>;
    /// Applies the configured `same` / `missing` defaults; same value as
    /// `get` used to return.
    pub fn get_or(&self, row: usize, col: usize) -> T;
    pub fn set(&mut self, row: usize, col: usize, value: T) -> anyhow::Result<()>;
    pub fn set_size(&mut self, size: usize) -> anyhow::Result<()>;
}
```

**对角线的语义要一次说清**

* `CondensedMatrix` 不存储对角线，但数学上它属于矩阵，所以 `get(i, i)` 返回 `Some(0.0)`。
* `NamedMatrix` 只有在 `set_diags` 之后才存对角；没存时 `get(i, i)` 同样返回 `Some(0.0)`；
  存了就是 `Some(diags[i])`。
* `set(i, i, v)` 在未启用对角时 `bail!`，但**两个类型的消息必须不同**：
  `NamedMatrix` 提示 "call `set_diags` first"，`CondensedMatrix` 没有这个入口，
  提示 "`CondensedMatrix` does not store a diagonal; use `NamedMatrix` if per-row diagonal
  values are needed"。原文让两个类型共用一个消息，`CondensedMatrix` 的报错会指向一个不存在的方法。
* **删掉"存了非法值时返回 `None`"这句话。** 那等于把 `NaN` 哨兵换成 `None` 哨兵：
  用户明明写进去一个值，读出来却是"缺失"。改为 `set_diags` / `set` 拒绝非有限值
  （`bail!`），保证"存进去的一定读得出来"。

### 2.1 `ScoringMatrix` 的 `same` / `missing` 怎么办

这是全文唯一一处"去哨兵"与既有特性正面冲突的地方，必须先定。

`dbscan` 与 `k_medoids` 的文档示例就是 `with_size_and_defaults(5, 0.0, 100.0)`，算法把
`missing = 100.0` 当作"不是邻居"。若 `get` 直接返回 `Option`，默认值无处安放：要么默认值
静默失效（行为变更未评估），要么 `get` 返回 `Some(默认值)`——哨兵原样保留。

**决定**：`get -> Option<T>` 只回答"这个格子有没有显式存过"；默认值走新增的 `get_or`。
`missing` 不是库发明的魔数，而是调用方声明的语义值，所以它留下，但只通过显式命名的方法生效。
`dbscan` / `k_medoids` 的读取点统一改成 `get_or`，行为逐位不变；若某处改用 `get` 再自己
`unwrap_or(100.0)`，等于把默认值复制进算法，评审时应拒收。

### 2.2 `MatrixView`：不要 `get_unchecked`

原方案给 trait 加一个 `get_unchecked`，doc 写 "Panics (debug) or is undefined (release)"。
这在本 crate 里不可能成立：`lib.rs` 是 `#![forbid(unsafe_code)]`，安全 Rust 的越界只会 panic，
不存在 UB；而一个公开的安全 trait 承诺 UB，也没有调用方能依赖。

**决定**：trait 只留一个 `get -> Option<T>`。

* 性能不靠"跳过检查"：`linkage_inplace` 直接吃 `CondensedMatrix`，Lance-Williams 更新在
  `data` 上按预算好的偏移做，根本不经过 trait；`linkage<M: MatrixView<f32>>` 是给外部实现者的
  泛型入口，本来就不是热点。带边界检查的 `Option` 在 LLVM 下通常能把分支优化掉，真正的开销
  在 trait 泛型与 `dyn` 分发。
* 若改造后 `hier_benchmark` 退化超过 5%，处理方式是让泛型入口按行预算 `&[f32]` 切片，
  而不是承诺 unchecked。

### 2.3 写入口的边界

`set -> Result` 只有在"没有别的写入口"时才是承诺。因此：

* `CondensedMatrix::data_mut` → `pub(crate)`（crate 外无消费者，`hier.rs` 在 crate 内）。
* `CondensedMatrix::data` 保留（只读，格式化与校验要用）。
* `pairmat::get_condensed_index` → `pub(crate)`，并从 `pairmat` 根撤掉 re-export。
  它自带 `debug_assert!(row < col)`，公开即等于公开一条 panic 路径；crate 内只有
  `condensed` / `named` / `hier` 用它。

### 2.4 `set_by_name` 必须传播

`NamedMatrix::set_by_name` 现在是 `self.set(i, j, value); Ok(())`——永远返回 `Ok`。
`set` 改 `Result` 后必须写成 `self.set(i, j, value)`，否则新加的错误正好被这里吞掉，
又回到"给了非法输入却报成功"。

## 3. 评估：`NaN` 与 `∞` 都退出公共 API

涉及 `crates/necom/src/eval/{pairwise,distance,coordinates,format,partition}.rs`。

**现状（逐条核对过）**

* `Metrics` 有 12 个 `f64` 字段（`ari`、`ami`、`homogeneity`、`completeness`、`v_measure`、
  `fmi`、`nmi`、`mi`、`ri`、`jaccard`、`precision`、`recall`），已加 `#[non_exhaustive]`。
* 空交集**已经**返回 12 个字段全 `f64::NAN`（第二批），不再是全 `0.0`。
* `DistanceMatrix::get_distance` 返回 `f64`，缺样本给 `NaN`。
* `coordinates.rs` 有 `DB_INFINITY_PROXY = 1e10`，多处 `return f64::NAN`，以及
  `calinski_harabasz` / `dunn` / `xie_beni` 等用 `f64::INFINITY` 表示"无界"。
* `format::format_metrics_row(values: &[f64])` 用 `v.is_finite()` 决定是否输出 `NA`。
  注意不是 `is_nan()`——`is_finite()` 同时覆盖 `NaN` 与 `INFINITY`，改造前要先看清这一点。

**目标**

```rust
/// Absent or undefined metrics are `None`; text output renders them as `NA`.
pub struct Metrics {
    pub ari: Option<f64>,
    // …12 个字段同型
}

pub trait DistanceMatrix {
    /// `None` when either sample is missing from this matrix.
    fn get_distance(&self, id1: &str, id2: &str) -> Option<f64>;
}

pub fn silhouette_score(partition: &LabelMap, dist_mat: &dyn DistanceMatrix) -> Option<f64>;
// dunn / c_index / gamma / tau / davies_bouldin_distance / calinski_harabasz /
// pbm / ball_hall / xie_beni / wemmert_gancarski 同型
```

**"未定义"与"无界"合并为一个 `None`**：`calinski_harabasz_score` 在 WGSS = BGSS = 0 时数学上
不可定义、簇间离散度为零时发散，这两种情况对调用方的意义相同——"这个数不能报"。让库层
返回 `Some(f64::INFINITY)` 再让输出层翻译成 `NA`，等于把哨兵从 `NaN` 换成 `INFINITY`，
不解决任何问题。

**严格样本集：`evaluate` 改严格，交集版另起名**

```rust
/// Evaluate two partitions that must label exactly the same samples.
pub fn evaluate(p1: &LabelMap, p2: &LabelMap) -> anyhow::Result<Metrics>;

/// Evaluate over the samples both partitions share; empty overlap is an error.
pub fn evaluate_overlap(p1: &LabelMap, p2: &LabelMap) -> anyhow::Result<Metrics>;
```

按不变式 1，样本集不一致属于"调用方给了不可能的输入"，应当是 `Result`。反过来的方案
（保留宽松默认、另加 `evaluate_strict`）会让默认行为继续静默丢样本，与本文的目标相反。
`evaluate_overlap` 在交集为空时仍然报错，而不是返回全 `NaN`——"没有共同样本"是输入问题，
不是"指标算不出来"。

**CLI 侧**

* 现有校验函数是 `ensure_partitions_align`（不是 `verify_same_sample_set`），另有
  `ensure_non_empty`、`ensure_names_cover_partition`、`ensure_coords_cover_partition`。
* `evaluate` 改严格后，`ensure_partitions_align` 可以删除（库会报同样的错），但
  **`--no-singletons` 的样本裁剪不能删**：它先 `p1.retain(|k, _| truth.contains_key(k))`、
  再检查过滤后是否为空，这是 CLI 的语义（评估集随参考集收缩），库不该知道。
  所以准确说法是"CLI 只保留 `--no-singletons` 的裁剪"，不是"只保留加载逻辑"。
* `format_metrics_row` 的签名跟着变 `&[Option<f64>]`，`None` 渲染 `NA`；`DB_INFINITY_PROXY` 删除。

## 4. 簇标识：`ClusterId`

涉及 `crates/necom/src/cut/partition.rs` 及其全部调用点。

**现状**：`Partition::assignment` 是 `HashMap<NodeId, usize>`，`0` 表示"未分配"；同一批
文件里 `clusters()` 的键、`format_scan_rows` 的 `ClusterID` 列、`partition_to_labels` 的
`u32` 三处各有一套"簇号"的类型。

**目标**

```rust
/// Identifier of one cluster in a partition.
///
/// `UNASSIGNED` (`0`) marks leaves that no cluster claimed; every other value is
/// a dense `1..=num_clusters()` label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClusterId(u32);

impl ClusterId {
    pub const UNASSIGNED: ClusterId = ClusterId(0);
    /// Builds an id from a raw number; `0` is `UNASSIGNED`.
    pub fn from_u32(raw: u32) -> Self;
    /// Returns the raw number used in the long-format output.
    pub fn as_u32(self) -> u32;
}

impl Partition {
    pub fn assignment(&self) -> &HashMap<NodeId, ClusterId>;
    pub fn from_assignment(assignment: HashMap<NodeId, ClusterId>) -> Self;
    pub fn clusters(&self) -> HashMap<ClusterId, Vec<NodeId>>;
    pub fn num_clusters(&self) -> usize; // 忽略 UNASSIGNED
}
```

`partition_to_labels` 里 `ClusterId -> u32` 变成 `as_u32()`，不再做 `try_from`（域已由
`ClusterId` 保证是 `u32`）。`eval::LabelMap` 故意**不**改用 `ClusterId`：评估里的标签 `0`
是合法簇，没有"未分配"语义，两个概念不应该共用一个类型。

**首发就做，不留到 0.5。** 现在 `Partition::assignment` 的 crate 外消费者只有 CLI，
newtype 是内部替换；发布之后就是 breaking。`partition_to_labels` 本来就要做 `usize → u32`
的 checked 转换，newtype 把这次转换挪到构造点，正好少一处运行时检查。

## 5. 叶名与顺序：`Tree` 的名字族

涉及 `crates/necom/src/phylo/tree/{stat,mod}.rs`、`query.rs`。

**现状（逐条核对过）**

* `stat::get_leaves` 用"压栈再 `pop`"，返回**逆文档序**：`((A,B),C)` 得到 `C, B, A`。
  `Tree::get_leaves` 的 doc 明写了这一点——所以问题不是"文档没说"，而是这个顺序本身是
  实现细节泄漏。
* `get_leaf_names` 在同一顺序上克隆出 `Vec<Option<String>>`；`get_names` 走 arena 插入序、
  返回 `Vec<String>`；`get_named_leaves` 返回 `BTreeSet<NodeId>`（按 id 升序）。
  四个入口三种顺序、四种返回类型。
* `cut_dynamic_tree` **没有**依赖这个逆序：它用 `traversal::preorder(root)` 过滤出叶，
  注释写明 "`tree.get_leaves()` returns a stack-based order and would break the
  contiguous-segment assumption"。所以本项不是"拆定时炸弹"，而是修好 `get_leaves` 之后，
  那段 preorder 过滤可以简化成 `get_leaves()`。

**目标**

```rust
impl Tree {
    /// Leaf IDs in document order (left to right in the Newick string).
    pub fn get_leaves(&self) -> Vec<NodeId>;
    /// Leaf names in document order; `None` for unnamed leaves.
    pub fn get_leaf_names(&self) -> Vec<Option<&str>>;
    /// All node names in document order (internal nodes included, unnamed skipped).
    pub fn get_names(&self) -> Vec<&str>;
    /// IDs of all named leaves under `id`, in document order.
    pub fn get_named_leaves(&self, id: NodeId) -> Vec<NodeId>;
}
```

* 顺序修正会改变 `get_leaves` / `get_leaf_names` / `get_names` 的输出，也会影响
  `clust::{upgma,nj}` 与 `eval::distance` 里"按叶序建矩阵"的行顺序——这些是同源一致的，
  但输出会变，需要在 `CHANGELOG` 写明。
* `get_named_leaves` 从 `BTreeSet` 改为 `Vec`，调用方若需要按 id 排序自行 `sort()`。
* `get_leaves` 的 doc 现在那段 "reverse document order" 说明要删，`docs/library.md` 的
  Pitfalls 段（"leaves come back depth-first with sibling order reversed"）同步删除。

## 6. 失败语义：三种写法收成一种

`crates/necom/src/phylo/tree/mod.rs`、`ops.rs`、`query.rs`、`stat.rs`。

**现状**

| 写法 | 代表 | 问题 |
| --- | --- | --- |
| `()` + 静默 | `Tree::remove_node` | 节点不存在时什么都不做，失败不可见 |
| `bool` | `Tree::set_node_name`、`Tree::set_node_property` | 无法区分"不存在"与"已软删除" |
| `Result` | `Tree::set_root` | 与同族 setter 不一致 |
| 退化数值 | `get_height` 对缺失/已删 id 返回 `0.0`；`diameter*` 空树返回 `0.0` | 与真实值同形 |

**目标**

* `set_node_name` / `set_node_property` / `set_node_length` → `anyhow::Result<()>`，
  消息统一为 `node {id} not found or deleted`。
* `remove_node` → `anyhow::Result<()>`，**恒递归**删除子树；节点不存在或已删除返回 `Err`。
* 非递归的"只删自己"降为 `pub(crate) fn remove_node_only`，仅供 `algo.rs` 里
  "根只有一个孩子 → 提升孩子为根、删掉旧根"这一处使用（那里不能递归，否则会连新根一起删）。
* "删自己、把子节点接到父节点"这一能力已经由 `ops::collapse_node` 实现（含枝长求和），
  把它提升为 `Tree::collapse_node(id) -> Result<()>` 并从 `tree` 根导出；
  公共面因此不再有"节点不可达但 `len()` 仍计数"的状态。
* `get_height` → `Option<f64>`（缺失/已删 → `None`）；`diameter*` → `Option<f64>`（空树 → `None`）。
* `colless` 的 `Option` 保留：`None` 同时表示"空树"与"非二叉"，两者都是"该指标不适用"，
  把两种情形都写进 doc 即可，不必再加一层 `Result`。

## 7. 签名形状

| 现状 | 目标 | 理由 |
| --- | --- | --- |
| `Tree::strip_topology(keep_length, keep_comment, remove_internal_labels, remove_leaf_labels)` | `strip_topology(&mut self, opts: StripTopology)`，四个字段统一 `keep_*` | 前两个 `keep_*`、后两个 `remove_*`，极性相反，调用点读不出来 |
| `Tree::to_svg(height, vskip, width)` | `to_svg(&self, opts: SvgOptions)` | 三个相邻裸 `f64`，顺序错即静默错 |
| `transform_matrix(matrix, method: &str, max_val, scale, offset, normalize)` | `TransformSpec { method: TransformMethod, max_val, scale, offset, normalize }` | 六个参数里三个相邻 `f32`，且 `max_val` 只对 `inv-linear` 有意义、`scale` / `offset` 只对 `linear` 有意义 |
| `format_clusters(clusters, format: &str)` | `format_clusters(clusters, format: ClusterFormat)` | 只认 `cluster` / `pair`，拼错只能运行期发现 |
| `vector_score(l1, l2, mode: &str, is_sim: bool, is_dis: bool)` | `vector_score(l1, l2, spec: VectorScoreSpec)` | `&str` 当枚举 + 两个互斥 `bool` |
| `Dbscan::perform_clustering(&mut self, &M) -> &Vec<Option<usize>>` | `-> &[Option<usize>]` | 返回 `&Vec` 让调用方以为能改长度 |
| `hier::linkage -> Result<Vec<Step>>`、`hier::linkage_inplace -> Vec<Step>` | 两者都 `-> anyhow::Result<Vec<Step>>` | 错误只来自空矩阵，同一个函数族不该有两种失败风格 |

新建的枚举都实现 `FromStr`（`ClusterFormat`、`TransformMethod`、`ScoreMode`），与
`MatrixFormat` / `RepMode` / `PartitionFormat` / `Linkage` 一致。

### 7.1 小型不一致（逐条决定）

| 项 | 决定 |
| --- | --- |
| 两个 `from_pair_scores_reader`（`NamedMatrix` 返回 `Self`，`ScoringMatrix` 返回 `(Self, Vec<String>)`） | 解析逻辑抽成 `pub(crate)` 共用函数，两个公开签名不变 |
| 三种"名字缺失"策略（`check_strict_names` 报错 / `write_subset` 返回缺失名 / `extract_common_lower_triangle` 少于两个公共名才报错） | 三种场景语义不同，保留，各自 doc 写清 |
| `Tree::from_reader` 返回 `Vec<Tree>`，名字没标明多树 | 不改名（会波及所有示例），doc 首句写明 "reads every tree in the stream" |
| `read_taxonomy` 没有 path 重载 | 补 `read_taxonomy_from_path`，与其余 loader 的 `from_file` / `from_reader` 分工一致 |
| `clust::hier::is_euclidean_squared` 是实现细节 | 降 `pub(crate)` |
| `clust::medoid::find_medoid`、`clust::format::{format_flat_clusters, format_flat_clusters_with_rep}` | 保留公开：前者是 `clust` 根入口，后者是输出契约 |
| `cut::scan::{ScanParams, run_scan, MAX_SCAN_STEPS}` 只在深路径 | 保留（`cut` 模块 doc 已声明它们是唯一例外），不强行上提 |

`get_` 前缀不做统一改名：`Tree` 上有三十余个 `get_*`，为风格一致性付一次全量 breaking
不划算。只保留一条规则——**同一概念只留一个名字**：`DistanceMatrix::get_distance` 是 trait
方法，`Tree::node_distance` 是树侧名字，两者各管一域，不再新增第三个叫法
（`node_distance_in` 保留为内部实现，若 crate 外无调用点则降 `pub(crate)`）。

## 8. 子模块可见性：一条路径

**规则**：一个公开符号只走一条路径。具体到模块，成本差别很大，逐个定：

| 模块 | 动作 | 说明 |
| --- | --- | --- |
| `pairmat` | 已达成 | 子模块私有 + 根 re-export，唯一的范本 |
| `eval` | 已达成 | 子模块私有 + 根 re-export（`format` 也已私有） |
| `clust` | 私有化 9 个子模块 | `dbscan` / `format` / `hier` / `k_medoids` / `mcl` / `medoid` / `nj` / `scan_dbscan` / `upgma`；根已 re-export 全部 21 个名字 |
| `cut` | 私有化 8 个子模块，保留 `scan` | 根已 re-export 21 个名字；`scan` 按模块 doc 的既有声明保持深路径例外 |
| `phylo` | **不动** | `Tree` 在 `phylo` 与 `phylo::tree` 两处，收掉要把 CLI 与 docs 里所有 `use` 改写，收益只是少一个别名；接受这一处重复并在模块 doc 注明 `phylo::Tree` 为 canonical |
| `phylo::tree` | 私有化 `io`，其余保留 | `io` 的 12 个自由函数上提到 `tree` 根，消除 `to_forest` 的"方法 + 自由函数"双路径；`algo` / `balance` / `distance` / `ops` / `query` / `stat` / `support` / `traversal` 没有上提副本，不存在第二条路径，保留 `pub mod` |

`clust` 的 21 个名字：`Dbscan`、`format_flat_clusters`、`format_flat_clusters_with_rep`、
`linkage`、`linkage_inplace`、`linkage_with_algo`、`to_tree`、`Algorithm`、`Linkage`、`Step`、
`KMedoids`、`Mcl`、`find_medoid`、`nj`、`best_eps`、`cluster_at`、`eps_values`、`scan`、
`EpsCriterion`、`ScanRow`、`upgma`。

`io` 的 12 个自由函数：`to_dot`、`to_forest`、`to_svg`、`to_newick`、`to_newick_subtree`、
`to_newick_with_format`、`from_file`、`from_reader`、`escape_nhx_value`、`compute_scale_bar`、
`format_display_text`、`parse_visual_props`。**这 12 个必须一个不漏地上提**：原文只写了
"`to_dot`、`to_svg`、`to_forest`、`to_newick*`"，漏掉的 5 个里有 CLI 正在用的
`escape_nhx_value` 与 `compute_scale_bar`，漏一个就编译不过。

**代价**：`docs/library.md`、`README.md`、`CHANGELOG.md` 里指向 `clust::hier::*`、
`cut::simple::*` 的示例要改写；`crates/necom-cli` 的 `use` 要跟着改（现在有
`clust::hier::{linkage_inplace, to_tree, Linkage}`、`tree::io::escape_nhx_value`、
`tree::io::compute_scale_bar`、`tree::io::to_forest`、`tree::ops::remove_properties_matching`）。

## 9. 明确保留的例外：`linalg`

`crates/necom/src/linalg.rs` 的数值内核继续返回 `f32`、继续不返回 `Result`，但要先把现状写准：

* 全部返回 `f32`（不是 `f64`）；`vector_score` 是唯一返回 `Result<f32>` 的入口。
* **它们没有 `assert!`。** 7 个双切片内核（`euclidean_distance`、`dot_product`、
  `jaccard_intersection`、`jaccard_union`、`cosine_similarity`、`weighted_jaccard_similarity`、
  `mean_absolute_error`）在 doc 里写的是 "Caller must ensure `a.len() == b.len()`; otherwise
  the result is silently incorrect"，实现靠 `zip` 截断。`pearson_correlation` /
  `spearman_correlation` 是例外，它们显式检查长度并返回 `NaN`。
* `mat compare` 不经 `vector_score`：它用函数指针表直接调 6 个方法。它现在安全是因为
  PHYLIP 矩阵必然方阵，不是因为校验。真正把用户数据挡在外面的是 `mat from-vector` 里的
  `feature::validate_uniform_length` + `vector_score`，以及 `clust::hier` 里同源切片的调用。

**决定**：不改返回类型（`f32` 与 `wide` 的分块一致，换 `f64` 只会让 SIMD 更贵），但给上述
7 个内核加 `debug_assert_eq!(a.len(), b.len())`，release 不加——debug 下测试能立刻抓到
长度错配，release 保持零开销。doc 的 "silently incorrect" 改为 "debug builds assert;
release builds truncate"，并把 `vector_score` 明确写成公开入口。

## 10. 实施顺序与验收

每一步都能独立编译、独立通过三项检查：

1. `ClusterId`（`cut/partition.rs` + 调用点）—— 纯类型替换，先做。
2. `Tree` 名字族与顺序（`stat.rs` / `mod.rs` / `query.rs` + `cut_dynamic_tree` 的 preorder 简化）。
3. 失败语义（`set_node_*` / `remove_node` / `collapse_node` / `get_height` / `diameter`）。
4. 矩阵 `Option` / `Result`（`condensed` / `named` / `scoring` / `MatrixView` + `clust` 全族）。
5. `eval` 的 `Option` 化（`pairwise` / `distance` / `coordinates` / `format` +
   `evaluate` / `evaluate_overlap` + `eval partition` 的 `NA` 渲染）。
6. 签名形状（options 结构体 + 枚举 + `FromStr`）。
7. 子模块私有化（`clust` / `cut` 的 `mod.rs`、`tree::io` 上提 + docs / CLI 的 `use`）。

每步验收：

* `cargo fmt --all --check`；
* `cargo clippy --workspace --all-targets -- -D warnings`；
* `cargo test --workspace`（含 doctest）；
* `cargo doc --no-deps -p necom` 无断链；
* 手工冒烟：`mat compare`（`NA` 列）、`eval partition`（样本集不一致的报错文案）、
  `mat transform --normalize`（对角读写路径；原文写的 `--diag` 不存在）、
  `cut scan-simple`（失败时不创建 `--stats-out`）。

全部完成后：`CHANGELOG.md` 的 `### Changed` 增一条总纲 + 每项一条；`docs/library.md` 的
Module map / Pitfalls 重写对应段落；`README.md` 的示例同步。

## 11. 明确不做

* `CondensedMatrix` 不实现 `MatrixView`：`linkage_inplace` 专用，`notes/design/clust-impl.md`
  也只承诺统一 `ScoringMatrix` 与 `NamedMatrix`。
* `Tree::is_rooted` 的结构启发式（根恰有两个孩子）：doc 已说明多分根会被报为 unrooted，保留。
* `anyhow` 统一错误处理（Newick 入口的 `TreeError` 除外，README 与 `docs/library.md` 已写明
  这个例外）、`#![forbid(unsafe_code)]`、单行英文 doc 风格：保持。
* `Metrics` 的 `#[non_exhaustive]`：保留，副作用（外部不能写函数式更新）已在 doc 写明。
* `eval::LabelMap` 不换 `ClusterId`：评估里的标签 `0` 是合法簇，没有"未分配"语义。
* `Partition` 不换成"每叶带簇号的扁平 `Vec`"：`HashMap` + 派生计数已经够用。
* 不引入 `NonZeroU32` 或 `enum ClusterId { Unassigned, Id(NonZeroU32) }`：`as_u32()` +
  `UNASSIGNED` 常量已经表达同一件事，且与输出契约（`ClusterID 0`）一一对应。
* 算法实现与数值结果：不在本次范围，另开审核。

## 12. 需要同步的设计文档

* `notes/design/eval-planned.md` 把 `run_single` / `run_batch` 当作 CLI 共享基础设施，
  与"呈现层是否留在库内"的未决项冲突。这一批只改返回类型，呈现层位置不动，
  所以设计文档要补一句"表头与指标名列仍由库输出，属稳定输出契约"，避免后来者以为可以拆。
* `notes/design/phylo.md` 早已同步（`Node` 字段可见性、`has_branch_lengths`），无需再改。
* `cut_dynamic_tree` 的 doc 建议补一句与 R `dynamicTreeCut::cutreeDynamic` 的对应关系
  （`cutree_*` 前缀已废弃，但用户仍会按旧名搜索）。
