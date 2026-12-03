# 首发前的 API 契约收敛

> 本文合并了上一轮 API 评审遗留的未落地条目（2026-12-03）；那一轮的笔记没有留在仓库里，
> 本文即完整清单。已落地的条目不再保留：它们要么已被 `CHANGELOG.md` 记录，要么已是代码现状。
> 上一批把风格、命名、校验下沉、可见性骨架统一完；这一批动的是**值语义**：
> 一个概念只允许一种表示，缺失不许伪装成合法值。

## 0. 五条不变式

1. **查询用 `Option`，校验用 `Result`。** `Option` 表示"这个问题没有答案"（越界、缺失、
   退化），`Result` 表示"调用方给了不可能的输入"（负阈值、长度不符、样本集不一致）。
2. **不许哨兵。** `0.0` 表示"没有距离"、`NaN` 表示"算不出来"、`0` 表示"未分配"、
   `1e10` 表示"无穷大"——这四类哨兵在本批全部从公共 API 消失，改为 `Option` 或专用类型。
   判据是**"这个值是不是在表示缺失"**，不是"这个数值长什么样"：同一叶到自己的距离、
   两个完全相同样本的距离，都是真 `0.0`，不属于本条禁止范围——所以 §2 里对角线返回
   `Some(0.0)` 与本节不矛盾。调用方自己声明的语义值（`ScoringMatrix` 的 `missing`）不算哨兵，
   但必须走显式命名的方法（§2.1）。
3. **同一个概念只有一个名字。** `get` / `try_get` 并存、`Vec<String>` 与 `Vec<&str>` 并存、
   `usize` 既当索引又当簇号，都要收敛。
4. **顺序是数据的一部分。** `get_leaves` 返回逆文档序是因为实现用栈；这不是文档没写清楚，
   而是数据模型错了。本批把顺序钉成"Newick 里的从左到右"。
5. **一处 panic 都算缺陷。** 公共函数遇到越界/未初始化只允许返回 `Option` 或 `Err`。
   `debug_assert!` 只允许出现在"文档已声明前置条件"的数值内核里（§9），并且同一模块必须有
   返回 `Result` 的公开入口做真校验；没有入口的内核不许只靠 `debug_assert`。

## 1. 决定总表

| 项 | 现状 | 目标 | 破坏面 |
| --- | --- | --- | --- |
| 矩阵读取 | `get -> f32`（越界 `0.0`）、`NamedMatrix` 另有 `try_get` | 只有 `get -> Option<f32>` | 大：所有取矩阵值的调用点 |
| 矩阵写入 | `set` 越界/对角静默丢弃 | `set -> Result<()>` | 中 |
| `ScoringMatrix` | `get -> T` 用 `same`/`missing` 填默认值、`set_size` 用 `assert!` | `get -> Option<T>` + `get_or`、`set_size -> Result` | 中 |
| `MatrixView` | `get -> T`，隐含"索引合法" | `get -> Option<T>` + `get_or -> T`；不引入 unchecked 版本（§2.2） | 中：`clust` 泛型入口 |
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
  `CondensedMatrix::get` 得 `0.0`。`try_get` 是"先查边界再调 `get`"，与 `get` 语义重叠，
  目前只有 `pairmat/tests.rs` 在用。
* `NamedMatrix::index` 返回 `usize`，doc 只有两句（"Linear condensed index for `(row, col)`.
  Requires `row != col`."）。`row == col` 时它把
  `(row, col)` 归一成 `(col, row)` 再调 `get_condensed_index`，得 `size * i - i(i+1)/2 - 1`：
  `i == 0` 结果 `usize::MAX`（回绕），一旦下标就是 panic；`i >= 1` **不 panic，静默返回另一个
  格子的下标**——`size = 4` 时 `index(1, 1) == 2`，而 `2` 正是 `(0, 3)` 的槽位。debug 下两种
  都被 `debug_assert!(row < col)` 拦下，release 下就是"一个 panic、一个读错值"。
  `Option` 化之后两种都不再可能。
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
    pub fn set(&mut self, row: usize, col: usize, value: T) -> anyhow::Result<()>;
    pub fn set_size(&mut self, size: usize) -> anyhow::Result<()>;
}

// mod.rs：默认值只挂在 trait 上，不分类型各写一份
pub trait MatrixView<T> {
    fn size(&self) -> usize;
    /// `None` when the cell has no value (out of bounds, or nothing stored).
    fn get(&self, row: usize, col: usize) -> Option<T>;
    /// The value algorithms use when a cell has no value; each implementation
    /// declares its own default (`same` / `missing`, diagonal, or `0.0`).
    fn get_or(&self, row: usize, col: usize) -> T;
}
```

**对角线的语义要一次说清**

* `CondensedMatrix` 不存储对角线，但数学上它属于矩阵，所以 `get(i, i)` 返回 `Some(0.0)`。
  这是真值不是哨兵：本批删的是"用 `0.0` 表示没有这个格子"，不是"用 `0.0` 表示距离为零"
  （§0 不变式 2 的判据）。
* `NamedMatrix` 只有在 `set_diags` 之后才存对角；没存时 `get(i, i)` 同样返回 `Some(0.0)`；
  存了就是 `Some(diags[i])`。
* `set(i, i, v)` 在未启用对角时 `bail!`，但**两个类型的消息必须不同**：
  `NamedMatrix` 提示 "call `set_diags` first"，`CondensedMatrix` 没有这个入口，
  提示 "`CondensedMatrix` does not store a diagonal; use `NamedMatrix` if per-row diagonal
  values are needed"。原文让两个类型共用一个消息，`CondensedMatrix` 的报错会指向一个不存在的方法。
* **删掉"存了非法值时返回 `None`"这句话。** 那等于把 `NaN` 哨兵换成 `None` 哨兵：
  用户明明写进去一个值，读出来却是"缺失"。第 4 步实施时验证过：`set_diags` **不能**顺手
  拒绝非有限值——`mat transform` 的 `sqrt`（负对角）与 `log`（零对角）会合法产出 `NaN`
  对角，`pairmat/tests.rs` 的 `test_transform_sqrt_negative` / `test_transform_log_nan_propagated`
  正依赖这条路径，拒绝会让合法变换直接失败。所以规则是：`set_diags` 只校验长度，写入的
  `NaN` 原样读回 `Some(NaN)`。
* `set` 不检查有限性：`mat transform` 的 `inv-linear` / `log` 在输入恰为 0 或 1 时会合法地
  产生 `f32::INFINITY`（`pairmat/transform.rs` 的变换结果走 `set`，`pairmat/tests.rs` 已把
  "变换后可读到 `INFINITY`"钉住；`get` 改 `Option` 后这条断言要跟着写成
  `assert_eq!(transformed.get(0, 1), Some(f32::INFINITY))`）。这个差异写进 doc，不要统一成
  "两个入口都拒绝非有限值"。

### 2.1 `ScoringMatrix` 的 `same` / `missing` 怎么办

这是全文唯一一处"去哨兵"与既有特性正面冲突的地方，必须先定。

`dbscan` 与 `k_medoids` 的文档示例就是 `with_size_and_defaults(5, 0.0, 100.0)`，算法把
`missing = 100.0` 当作"不是邻居"。若 `get` 直接返回 `Option`，默认值无处安放：要么默认值
静默失效（行为变更未评估），要么 `get` 返回 `Some(默认值)`——哨兵原样保留。

**决定**：`get -> Option<T>` 只回答"这个格子有没有显式存过"；默认值走 `MatrixView` 上新
增的 `get_or -> T`（§2.2）。`missing` 不是库发明的魔数，而是调用方声明的语义值，所以它留下，
但只通过显式命名的方法生效。

**这个决定必须落到 trait 上**：`linkage` / `dbscan` / `k_medoids` / `mcl` / `find_medoid`
都是 `M: MatrixView<T>` 的泛型函数，拿不到 `ScoringMatrix` 的固有方法。所以 `get_or` 是
trait 的必备方法，由实现声明"这一格没有值时用什么"：`ScoringMatrix` 给 `same` / `missing`，
`NamedMatrix` 给对角值或 `0.0`（`CondensedMatrix` 不实现 `MatrixView`，见 §11）。泛型算法
一律读 `get_or`，行为逐位不变；若某处改用 `get` 再自己 `unwrap_or(100.0)`，等于把默认值
复制进算法，评审时应拒收。

### 2.2 `MatrixView`：不要 `get_unchecked`

原方案给 trait 加一个 `get_unchecked`，doc 写 "Panics (debug) or is undefined (release)"。
这在本 crate 里不可能成立：`lib.rs` 是 `#![forbid(unsafe_code)]`，安全 Rust 的越界只会 panic，
不存在 UB；而一个公开的安全 trait 承诺 UB，也没有调用方能依赖。

**决定**：trait 留两个带检查的方法——`get -> Option<T>` 回答"有没有值"，`get_or -> T`
给出"没有值时用什么"；不引入 unchecked 版本。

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
* `pairmat::get_condensed_index` → `pub(crate)`：`pairmat/mod.rs` 的 `pub use` 改成
  `pub(crate) use`。不能整条撤掉——`clust/hier.rs` 的
  `use crate::pairmat::{get_condensed_index, CondensedMatrix, MatrixView}` 会因此断掉。
  它自带 `debug_assert!(row < col)`，公开即等于公开一条 panic 路径；crate 内用它的是
  `condensed` / `named` / `hier` 三处生产代码，外加 `pairmat/tests.rs` 里 7 处断言——
  测试走的是 `super::condensed::` 路径，改 `pub(crate)` 不受影响。

### 2.4 `set_by_name` 必须传播

`NamedMatrix::set_by_name` 现在是 `self.set(i, j, value); Ok(())`——永远返回 `Ok`。
`set` 改 `Result` 后必须写成 `self.set(i, j, value)`，否则新加的错误正好被这里吞掉，
又回到"给了非法输入却报成功"。

## 3. 评估：`NaN` 与 `∞` 都退出公共 API

涉及 `crates/necom/src/eval/{mod,pairwise,distance,coordinates,format,partition}.rs`。

**现状（逐条核对过）**

* `Metrics` 有 12 个 `f64` 字段（`ari`、`ami`、`homogeneity`、`completeness`、`v_measure`、
  `fmi`、`nmi`、`mi`、`ri`、`jaccard`、`precision`、`recall`），已加 `#[non_exhaustive]`。
* 空交集**已经**返回 12 个字段全 `f64::NAN`（第二批），不再是全 `0.0`。
* `DistanceMatrix::get_distance` 返回 `f64`，缺样本给 `NaN`。
* `DB_INFINITY_PROXY = 1e10` 有**两份**：`coordinates.rs` 与 `distance.rs` 各定义一次
  （后者供 `davies_bouldin_distance_score` 用），清理时要两处都删。
* 多处 `return f64::NAN`，以及 `calinski_harabasz` / `dunn` / `xie_beni` 等用 `f64::INFINITY`
  表示"无界"。
* `format::format_metrics_row(values: &[f64])` 用 `v.is_finite()` 决定是否输出 `NA`。
  注意不是 `is_nan()`——`is_finite()` 同时覆盖 `NaN` 与 `INFINITY`，改造前要先看清这一点。
* 取值侧还有三个包装函数，签名同样是 `Vec<f64>`：`external_metric_values(&Metrics)`、
  `distance_metric_values`、`coord_metric_values`。`eval/mod.rs` 的 `run_single` / `run_batch`
  把它们直接喂给 `format_metrics_row`。`Option` 化必须一路穿到底——只在指标函数上改，
  这三个包装就会写回 `unwrap_or(f64::NAN)`，等于把哨兵搬了个位置。
* `eval/mod.rs` 的模块 doc 现在写的是 "Metrics return plain `f64` and signal degenerate
  inputs … `f64::NAN` … `f64::INFINITY`"。改造后要整段重写，否则模块文档与签名互相打脸。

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
// dunn / c_index / gamma / tau / davies_bouldin_distance_score / calinski_harabasz /
// pbm / ball_hall / xie_beni / wemmert_gancarski 同型；坐标版另有 davies_bouldin_score
```

**"未定义"与"无界"合并为一个 `None`**：`calinski_harabasz_score` 在 WGSS = BGSS = 0 时数学上
不可定义、簇间离散度为零时发散，这两种情况对调用方的意义相同——"这个数不能报"。让库层
返回 `Some(f64::INFINITY)` 再让输出层翻译成 `NA`，等于把哨兵从 `NaN` 换成 `INFINITY`，
不解决任何问题。

**`Metrics` 的 NaN 说明段落要删**：`pairwise.rs` 顶部 doc 现在写"空交集时每个字段填
`f64::NAN`；因为 `NaN != NaN`，两个这样的结果永远不相等，请逐字段 `is_nan()`"。字段改
`Option` 后这段话全部作废，替换成"没有算出的指标是 `None`"。顺带一个收益：`#[derive(PartialEq)]`
本来就派生在 `Metrics` 上（`pairwise.rs:13`），只是此前被 `NaN` 弄成永远不等；字段改 `Option`
后它才真正有意义——`None == None` 为真，同一份输入两次评估的结果可以相等比较。

**严格样本集：`evaluate` 改严格，交集版另起名**

```rust
/// Evaluate two partitions that must label exactly the same samples.
pub fn evaluate(p1: &LabelMap, p2: &LabelMap) -> anyhow::Result<Metrics>;

/// Evaluate over the samples both partitions share; empty overlap is an error.
pub fn evaluate_overlap(p1: &LabelMap, p2: &LabelMap) -> anyhow::Result<Metrics>;
```

按不变式 1，样本集不一致属于"调用方给了不可能的输入"，应当是 `Result`。反过来的方案
（保留宽松默认、另加 `evaluate_strict`）会让默认行为继续静默丢样本，与本文的目标相反。
`evaluate_overlap` 在交集为空时仍然报错，而不是返回全 `None`——"没有共同样本"是输入问题，
不是"指标算不出来"。

**CLI 侧**

* 现有校验函数是 `ensure_partitions_align`（不是 `verify_same_sample_set`），另有
  `ensure_non_empty`、`ensure_names_cover_partition`、`ensure_coords_cover_partition`，
  都在 CLI 的 `eval/partition.rs`，不在库里。
* `evaluate` 改严格后，`ensure_partitions_align` **仍然保留**：它的文案带侧别（`p1` /
  `truth`）、缺失样本名，批模式下带 group 名，库层的 `Err` 给不出同等定位信息。库返回的
  `Err` 只当最后一道防线，CLI 提前拦下并给出可操作的报错。
* **`--no-singletons` 的样本裁剪不能删**：它先 `p1.retain(|k, _| truth.contains_key(k))`、
  再检查过滤后是否为空，这是 CLI 的语义（评估集随参考集收缩），库不该知道。
  所以准确说法是"CLI 只保留 `--no-singletons` 的裁剪"，不是"只保留加载逻辑"。
* `format_metrics_row` 的签名跟着变 `&[Option<f64>]`，`None` 渲染 `NA`。`is_finite` 兜底保留
  （`mat compare` 走的是另一条路径，仍可能产出 `Inf`），但主路径只剩 `None`。
  `DB_INFINITY_PROXY` 删除。
* `run_single` 现在裸调 `evaluate(p1, p2)` 并把返回值直接交给格式化函数；`evaluate` 改
  `Result` 后必须 `?`。`run_batch` 要单独定：它循环多个 group，直接 `?` 会让批量在第一个
  不一致的组上中断，而报错里没有组名——用 `map_err(|e| anyhow!("group {group}: {e}"))`
  或明确决定"整批失败"。这条在实施时定死，别留给调用方猜。

**实施时定下的细节（已落笔，与上文一致）**

* **`k < 2` 的 `Some(0.0)` 也一并清掉**：`silhouette_score`、`dunn_score`、
  `davies_bouldin_distance_score`（及坐标版的 `davies_bouldin_score`）原来在"只有一个簇"时
  返回 `0.0`，注释明写 "undefined … return 0.0 for consistency"——这就是不变式 2 要清掉的
  哨兵，`0.0` 读起来还是"最好"。现在一律 `None`。附带效果：`clust scan-dbscan` 在某个 `eps`
  只切出一个簇时，`Silhouette` / `DBIndex` 列打印 `NA`（原先打印 `0`），
  `--opt-eps silhouette` 排序时该行落底（`EpsCriterion::score` 用
  `unwrap_or(f64::NEG_INFINITY)`，只作排序键，不对外报数）。
* **`ScanRow::{silhouette, db_index}` 跟着改 `Option<f64>`**：它是上面两个函数的结果载体，
  不改就把 `None` 又压回 `f64`。
* **`Metrics` 的 12 个字段在成功路径上恒为 `Some`**：字段是 `Option` 的意义在于
  "没算出来的指标"这个表达存在，而不代表 `evaluate` 会经常返回 `None` 字段——退化的输入已经
  在入口变成 `Err`。`Metrics::default()` 仍是全 `None`，可用作"未计算"的初值。
* **`evaluate` 对空输入也报错**：`common_keys` 为空（双方都是空分区）时 `bail!("no samples to
  evaluate")`，否则会走出一条 ARI = 1.0 的荒谬路径。
* **`run_batch` 定死为"整批失败，报错带组名"**：不跳过、不标记该组为 `NA`。批量评估的两侧
  样本集不一致属于输入错误，静默产出一行 `NA` 会让调用方以为"这组指标恰好算不出来"。
* **`normalize_labels` 的 `unwrap` 去掉**：改为返回 `anyhow::Result`，缺样本时
  `bail!("sample '{key}' is missing from this partition")`。调用点已保证不会触发，
  但代价是零，`unwrap` 不该留在库里。
* **`TreeDistance::get_distance` 用 `.ok()`**：`node_distance_in` 返回 `anyhow::Result`，
  两个 id 都来自叶子名表，`Err` 意味着树无法解析这一对——按 trait 契约报 `None`。

## 4. 簇标识：`ClusterId`

涉及 `crates/necom/src/cut/partition.rs` 及其全部调用点。

**现状**：`Partition::assignment` 是 `HashMap<NodeId, usize>`，`0` 表示"未分配"；同一批
文件里 `clusters()` 的键、`format_scan_rows` 的 `ClusterID` 列、`partition_to_labels` 的
`u32` 三处各有一套"簇号"的类型。

**目标**

```rust
/// Identifier of one cluster in a partition.
///
/// `UNASSIGNED` (`0`) marks leaves that no cluster claimed. Any other value is a
/// cluster label; `Partition` constructors keep labels dense in `1..=num_clusters()`.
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
是合法簇，没有"未分配"语义，两个概念不应该共用一个类型。`dbscan` 的
`&[Option<usize>]`、`k_medoids` / `mcl` 的 `Vec<Vec<usize>>` 也保持原样：它们是一次性算法
输出，不承载"未分配"语义，不换成 `ClusterId`。

"dense" 是 `Partition` 构造侧的约定，不是 `ClusterId` 的承诺：`from_assignment` 是公开的、
不做重编号，现有非连续簇号（`1` / `3` / `5`）的测试继续有效；`num_clusters()` 仍按"过滤
`0`"计数。所以 doc 只把 dense 写成构造约定，别写成类型不变式。

**首发就做，不留到 0.5。** `Partition::assignment` 的字段本来就是 `pub(crate)`，crate 外
消费者是 **0**（CLI 也不调 `assignment()`，只用 `partition_to_labels` / `format_scan_rows`
这类上层函数），newtype 是纯内部替换；发布之后就是 breaking。`partition_to_labels` 本来就要
做 `usize → u32` 的 checked 转换，newtype 把这次转换挪到构造点，正好少一处运行时检查。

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

* 顺序修正**不改任何算法结果**。crate 内 `get_leaves()` 的调用点逐个数过：
  会进输出的顺序相关路径有两处——`cut/hybrid.rs` 的 `missing_names` 报错名单（`:121` 直接
  `for leaf_id in tree.get_leaves()`），以及 `cut/simple.rs` 的 `cut_k` 退化分支（`k >= n_leaves`
  时 `simple.rs:18-27` 按叶序 `enumerate()` 发簇号；改序后簇号分配会变，但仍是"每叶一个簇"，
  输出结构不变）。`hybrid.rs:470` 的 `assignment.entry(node_id).or_insert(0)` 只是补 0，
  不产生文案。其余全是无关或测试——`eval/distance.rs` 拿它建 `HashMap`；`phylo/tree/query.rs`
  直接 `.into_iter().collect::<BTreeSet<_>>()`；`cut/partition.rs` 五处、`clust/hier.rs` 五处、
  `clust/nj.rs` 与 `clust/upgma.rs` 各一处全在 `#[test]` 里；CLI 只有 `cut/simple.rs` 一处
  且只取 `.len()`；`cut_dynamic_tree` 已经绕开。`CHANGELOG` 按"公共 API 的输出顺序"写，
  别写成"聚类结果变化"；退化分支的簇号分配要单独带一句。
* 有一处会被这次修改暴露出来：`phylo/tree/algo.rs` 的 `leaf_name_order` 注释写
  "left-to-right order"，实现却调 `get_leaf_names()`（逆序），于是 OLO 的两个测试同时接受
  `expected` 与 `expected_rev`。顺序修好后要把 `expected_rev` 分支删掉，让测试真正钉住
  "从左到右"。
* `get_named_leaves` 从 `BTreeSet` 改为 `Vec`，**零迁移成本**：全仓（库、CLI、docs、测试）
  没有任何调用点，只有 `Tree::get_named_leaves` → `query::get_named_leaves` 这一层委托。
  `is_monophyletic` 不经过它——它自己用 `get_subtree(id)` + `get_leaves()` 建 `BTreeSet`。
  返回顺序按本节目标定为文档序，需要按 id 排序的调用方自行 `sort()`。
* `stat` 的自由函数保持现有形状（`stat::get_leaves(tree, id)`、`stat::get_leaf_names(tree, id)`
  都带子树根，`stat` 仍是 `pub mod`），只修顺序；`Tree` 上那四个方法是"取根再委托"的薄层，
  所以顺序修正要落在 `stat` 层，两处一起改，否则 `Tree::get_leaves` 与被它委托的函数会不一致。
* `get_names` 现在直接读 arena 插入序（`tree.nodes.iter()`），改文档序要换成 `preorder` 遍历，
  返回类型同时从 `Vec<String>` 变 `Vec<&str>`。调用点只有 `ops.rs` 的四处测试（`Vec<_>` 与
  `HashSet<_>` 都吃 `&str`），CLI 不调 `Tree::get_names`——注意 `NamedMatrix` /
  `ScoringMatrix` 上有一堆同名方法，别改错对象。
* `get_leaves` 的 doc 现在那段 "reverse document order" 说明要删，`docs/library.md` 的
  Pitfalls 段（"leaves come back depth-first with sibling order reversed"）同步删除。

## 6. 失败语义：三种写法收成一种

`crates/necom/src/phylo/tree/mod.rs`、`ops.rs`、`query.rs`、`stat.rs`。

**现状**

| 写法 | 代表 | 问题 |
| --- | --- | --- |
| `()` + 静默 | `Tree::remove_node` | 节点不存在时什么都不做，失败不可见 |
| `bool` | `Tree::set_node_name`、`Tree::set_node_property`、`Tree::set_node_length` | 无法区分"不存在"与"已软删除" |
| `Result` | `Tree::set_root` | 与同族 setter 不一致 |
| 退化数值 | `get_height` 对缺失/已删 id 返回 `0.0`；`diameter*` 空树返回 `0.0` | 与真实值同形 |

`diameter` 这条没有 CLI 消费者（`nwk stat` 走 `TreeSummary`，不含 `diameter`），所以
`Option` 化只影响库 API 与测试，风险低。

**目标**

* `set_node_name` / `set_node_property` / `set_node_length` → `anyhow::Result<()>`，
  消息统一为 `node {id} not found or deleted`。
* `set_node_length` 只对"id 不存在/已删"报错；零、负值与非有限值继续沿用 `Node::set_length`
  的归一化（存成 `None`，等于清除长度）。现有测试已钉住这条，不改成报错——长度合不合法属于
  调用方的数据校验，不属于 setter。
* `remove_node` → `anyhow::Result<()>`，**恒递归**删除子树；节点不存在或已删除返回 `Err`。
  同时去掉 `recursive: bool`：一个裸 `bool` 既没有命名，又把"删自己"和"删子树"压成同一个
  调用形状。实现用**薄包装**：`ops::remove_node(tree, id, recursive)` 保持 `()`（它本来就在
  `get_node(id).is_none()` 时直接返回），公开方法先 `get_node` 再 `bail!`。crate 内 5 处调用
  （`algo.rs` 3 处、`ops.rs` 2 处）只需把 `tree.remove_node(id, true)` 改写为
  `ops::remove_node(tree, id, true)`，**不需要处理 `Err`**——`Err` 只在公开入口产生，否则
  `prune_nodes` / `condense_subtree` 内部会冒出一堆永远走不到的 `?`。
* 非递归的"只删自己"降为 `pub(crate) fn remove_node_keeping_children`（内部仍是
  `ops::remove_node(.., false)`）；名字点明它保留子节点，doc 也写清子节点会失去父节点。
  目前非递归调用只有 `algo.rs` 的"根只有一个孩子 → 提升孩子为根、删掉旧根"一处，加上
  `phylo/tree/tests.rs` 的三处测试（`tests.rs:82`、`tests.rs:1166` 是非递归，`tests.rs:829`
  是递归）；前两者改名，后者改成 `tree.remove_node(c_id).unwrap()`，生产路径就只剩
  `algo.rs` 一处。
* `prune_where` **不在本批改造范围内**，签名保持 `()`。它的待删 id 来自活节点快照
  （`!n.deleted` 过滤）；同一批里祖先先被删掉后，后代的 id 确实指向 deleted 节点，但这不会
  出错：`ops::remove_node`（`ops.rs:153-156`）开头就是 `if tree.get_node(id).is_none()`
  `{ return; }`，而 `Tree::get_node`（`mod.rs:75-77`）已过滤 `deleted`，所以对已删 id 的调用
  本来就是空操作，不需要补守卫（`algo::prune_nodes` 第 3 步的 `if let Some(node)` 是为了读
  `node.children` 判断是否变叶，不是防这个）。写成 `Result` 只会制造一个永远不可达的
  `Err` 分支。
* `algo::prune_nodes` **已经是** `anyhow::Result<()>`（`algo.rs:712`），不是待改项；
  `prune_where` 也不在它上层——`ops::prune_where` 直接调 `remove_node(tree, id, true)`，
  与 `prune_nodes` 是两条平行路径。
* `collapse_node` **已经**是 `Tree::collapse_node(id) -> Result<()>`（`tree/mod.rs` 委托
  `ops::collapse_node`，含枝长求和），本批不需要再"提升"，只需确认它从 `tree` 根可达、
  doc 说清语义。
* "节点不可达但 `len()` 仍计数"只剩 `Tree::detach_node` 一条路径（把子树摘下、不删除）；
  `remove_node` 恒递归后不再产生这种状态，在 `detach_node` 的 doc 里写明。
* `get_height` → `Option<f64>`（缺失/已删 → `None`）；`diameter*` → `Option<f64>`（空树 → `None`）。
  入口是 `stat::diameter` 与 `Tree::diameter` / `diameter_weighted` / `diameter_unweighted`。
* `colless` 的 `Option` 保留：`None` 同时表示"空树"与"非二叉"，两者都是"该指标不适用"，
  把两种情形都写进 doc 即可，不必再加一层 `Result`。

**CLI 迁移成本**：`set_node_*` 的 `bool` 返回值目前**全被忽略**，只有三处调用点：
`nwk/rename.rs`（`set_node_name`）、`nwk/comment.rs`（`set_node_property`）、`nwk/common.rs`
的 `display_height`（`get_height`）。前两处的 id 来自 `tree.get_lca()?`，必然是活节点，
加一个 `?` 即可。`display_height` 现在是
`.map(|r| tree.get_height(r, true)).unwrap_or(0.0)`，改 `Option` 后是
`.and_then(|r| tree.get_height(r, true)).unwrap_or(0.0)`——**这个 `unwrap_or(0.0)` 留在 CLI**，
它是展示默认值，不该由库提供（正是 §0 不变式 2 要区分的东西）。`diameter*` 无 CLI 消费者，
`nwk stat` 走的是 `TreeSummary`，不含 `get_height`。

## 7. 签名形状

| 现状 | 目标 | 理由 |
| --- | --- | --- |
| `Tree::strip_topology(keep_length, keep_comment, remove_internal_labels, remove_leaf_labels)` | `strip_topology(&mut self, opts: StripTopology)`，四个字段统一 `keep_*` | 前两个 `keep_*`、后两个 `remove_*`，极性相反，调用点读不出来 |
| `Tree::to_svg(height, vskip, width)` | `to_svg(&self, opts: SvgOptions)` | 三个相邻裸 `f64`，顺序错即静默错 |
| `transform_matrix(matrix, method: &str, max_val, scale, offset, normalize)` | `TransformSpec { method: TransformMethod, max_val, scale, offset, normalize }` | 六个参数里三个相邻 `f32`，且 `max_val` 只对 `inv-linear` 有意义、`scale` / `offset` 只对 `linear` 有意义 |
| `format_clusters(clusters, format: &str)` | `format_clusters(clusters, format: ClusterFormat)` | 只认 `cluster` / `pair`，拼错只能运行期发现 |
| `vector_score(l1, l2, mode: &str, is_sim: bool, is_dis: bool)` | `vector_score(l1, l2, spec: VectorScoreSpec)`，`VectorScoreSpec { mode: ScoreMode, conversion: ScoreConversion }` | `&str` 当枚举。**实施修正**：`is_sim` / `is_dis` 并不互斥——`help/mat/from-vector.md` 明说「When both `--sim` and `--dis` are given, the conversion is applied in the order distance -> similarity -> dissimilarity」，所以不能用三态枚举，改用四态 `ScoreConversion`（`None` / `DistanceToSimilarity` / `SimilarityToDissimilarity` / `DistanceToDissimilarity`），四个状态恰好是原两个 bool 的四种组合 |
| `Dbscan::perform_clustering(&mut self, &M) -> &Vec<Option<usize>>` | `-> &[Option<usize>]` | 返回 `&Vec` 让调用方以为能改长度 |
| `hier::linkage -> Result<Vec<Step>>`、`hier::linkage_inplace -> Vec<Step>` | `linkage_inplace` 维持 `Vec<Step>`；若要改成 `Result`，先定义一个新的失败条件 | `linkage` 的 `Err` 实际不可达（数据长度恰为 `n*(n-1)/2`，`CondensedMatrix::from_vec` 不会报错），改成 `Result` 只是把两个函数排成同一形状；空矩阵也不报错，别拿"错误只来自空矩阵"当理由 |

新建的枚举都实现 `FromStr` 与 `Display`（`ClusterFormat`、`TransformMethod`、`ScoreMode`），
与 `MatrixFormat` / `RepMode` / `PartitionFormat` / `Linkage` 一致——这四个现有枚举都同时有
`name()`、`FromStr`、`Display`，照抄即可。

**实施中定下的两个默认值**：

* `TransformSpec::new` 的 `max_val` 取 **1.0**，不是 0.0。`InvLinear` 是经典的
  「距离转相似度」映射 `1 - d`；取 0.0 会让每个值变成负数（`test_transform_inv_linear_diagonal`
  直接抓到这个错误）。1.0 也正是 CLI `--max-val` 的 clap 默认值。
* `StripTopology` / `SvgOptions` / `TransformSpec` / `VectorScoreSpec` 一律
  `Default`（或 `new`）+ 逐字段赋值，与 `DynamicTreeOptions` / `HybridOptions` 一致；
  `#[non_exhaustive]` 保留（挡外部 struct literal），因此 CLI 不能写字面量，
  只能 `let mut opts = X::default(); opts.field = ...`。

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

`get_` 前缀不做统一改名：`Tree` 上的 `get_*` 有十几个，为风格一致性付一次全量 breaking
不划算。只保留一条规则——**同一概念只留一个名字**：`DistanceMatrix::get_distance` 是 trait
方法，`Tree::node_distance` 是树侧名字，两者各管一域，不再新增第三个叫法。

`node_distance_in` 保留公开（原计划降 `pub(crate)`，复审后推翻）：它是循环里「单位只算一次」
的唯一入口——`node_distance` 每次调用都重扫一遍 `has_branch_lengths`，外部按叶对循环会退化到
O(n³)；且两者是不同语义（单位自动 vs 显式），不是同一概念的另一拼写。`TreeDistance` 就是
「构造时定单位、循环里算距离」这个模式的 crate 内实现。代价是多一个公开名字，已在 doc 里写明分工。

## 8. 子模块可见性：一条路径

**规则**：一个公开符号只走一条路径。具体到模块，成本差别很大，逐个定：

| 模块 | 动作 | 说明 |
| --- | --- | --- |
| `pairmat` | 已达成 | 子模块私有 + 根 re-export，唯一的范本 |
| `eval` | 已达成 | 子模块私有 + 根 re-export（`format` 也已私有） |
| `clust` | 私有化 9 个子模块 | `dbscan` / `format` / `hier` / `k_medoids` / `mcl` / `medoid` / `nj` / `scan_dbscan` / `upgma`；根已 re-export 21 个名字，另有 `connected_components` 直接定义在 `clust/mod.rs`，共 22 个公共名 |
| `cut` | 私有化 8 个子模块，保留 `scan` | 根已 re-export 22 个名字，另有 5 个根公开项（`CutSpec`、`dispatch_cut`、`cut`、`validate_method`、`apply_support_filter`），共 27 个；`scan` 按模块 doc 的既有声明保持深路径例外 |
| `phylo` | **不动** | `Tree` 在 `phylo` 与 `phylo::tree` 两处，收掉要把 CLI 与 docs 里所有 `use` 改写，收益只是少一个别名；接受这一处重复并在模块 doc 注明 `phylo::Tree` 为 canonical |
| `phylo::tree` | 私有化 `io`，其余保留 | `io` 的 12 个自由函数上提到 `tree` 根。注意双路径**消不掉**：`Tree` 已有 `to_newick*` / `to_dot` / `to_svg` / `to_forest` / `from_file` / `from_reader` 方法，上提后方法仍在，只是从 `tree::io::to_forest` 变成 `tree::to_forest`。分工写进 doc：单棵树用方法，批量/流式用自由函数。`algo` / `balance` / `distance` / `ops` / `query` / `stat` / `support` / `traversal` 保留 `pub mod` |

`clust` 的 22 个名字：`Dbscan`、`format_flat_clusters`、`format_flat_clusters_with_rep`、
`linkage`、`linkage_inplace`、`linkage_with_algo`、`to_tree`、`Algorithm`、`Linkage`、`Step`、
`KMedoids`、`Mcl`、`find_medoid`、`nj`、`best_eps`、`cluster_at`、`eps_values`、`scan`、
`EpsCriterion`、`ScanRow`、`upgma`、`connected_components`。

`io` 的 12 个自由函数：`to_dot`、`to_forest`、`to_svg`、`to_newick`、`to_newick_subtree`、
`to_newick_with_format`、`from_file`、`from_reader`、`escape_nhx_value`、`compute_scale_bar`、
`format_display_text`、`parse_visual_props`。**这 12 个必须一个不漏地上提**：原文只写了
"`to_dot`、`to_svg`、`to_forest`、`to_newick*`"，漏掉的 6 个里有 CLI 正在用的
`escape_nhx_value` 与 `compute_scale_bar`，漏一个就编译不过。

**代价**：`docs/library.md`、`README.md`、`CHANGELOG.md` 里指向 `clust::hier::*`、
`cut::simple::*` 的示例要改写；`crates/necom-cli` 的 `use` 要跟着改。CLI 里用到深路径的
位置至少有：`clust` 的 `hier` / `dbscan` / `cc` / `k_medoids` / `scan_dbscan` / `mcl` 各
文件，`nwk` 的 `common.rs`（`escape_nhx_value`）、`to_tex.rs`（`compute_scale_bar`、
`to_forest`）、`comment.rs` / `reroot.rs`（`ops::remove_properties_matching` 一类）。
私有化前先用 `grep` 把 `clust::` / `tree::ops::` / `tree::io::` 全找一遍，别只靠这份清单。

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

这与 §0 不变式 5 不矛盾，但边界要写清：`debug_assert` 只允许出现在"doc 已声明前置条件"的
内核里，且同一模块必须有返回 `Result` 的公开入口（这里的 `vector_score`）承担真正的校验；
没有这样入口的内核，不许只靠 `debug_assert`。

## 10. 实施顺序与验收

每一步都能独立编译、独立通过三项检查：

1. `ClusterId`（`cut/partition.rs` + 调用点）—— 纯类型替换，先做。
2. `Tree` 名字族与顺序（`stat.rs` / `mod.rs` / `query.rs` + `cut_dynamic_tree` 的 preorder 简化）。
3. 失败语义（`set_node_*` / `remove_node` / `get_height` / `diameter`）。
   `prune_where` 签名不动（`ops::remove_node` 对缺失/已删 id 已早退，`prune_where` 无需改）；
   `prune_nodes` 已经是 `Result`；
   `collapse_node` 已存在，不在这一步。
4. 矩阵 `Option` / `Result`（`condensed` / `named` / `scoring` / `MatrixView` + `clust` 全族）。
   先定 `MatrixView` 的 `get` / `get_or`（§2.1、§2.2），再改实现。
5. `eval` 的 `Option` 化（`pairwise` / `distance` / `coordinates` / `format` / `eval/mod.rs`
   的模块 doc + `evaluate` / `evaluate_overlap` + `format_metrics_row` + 三个
   `*_metric_values` + `run_single` / `run_batch` 的错误传播 + `eval partition` 的 `NA` 渲染）。
6. 签名形状（options 结构体 + 枚举 + `FromStr` / `Display`）。
7. 子模块私有化（`clust` / `cut` 的 `mod.rs`、`tree::io` 上提 + docs / CLI 的 `use`）。

每步验收：

* `cargo fmt --all --check`；
* `cargo clippy --workspace --all-targets -- -D warnings`；
* `cargo test --workspace`（含 doctest）；
* `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p necom` 无 warning、无断链（只跑
  `cargo doc` 不设 `RUSTDOCFLAGS`，断链只是 warning，退出码仍是 0）；
* 手工冒烟：`eval partition`（样本集不一致的报错文案）、`mat transform --normalize`
  （对角读写路径；`--diag` 这个参数不存在）、`cut scan-simple`（失败时不创建 `--stats-out`）。
  `mat compare` 的 `NA` 列不属于本批：它来自 CLI 的 `is_finite()` 判断，本批只把库里的
  `NaN` 换 `Option`，冒烟时确认 `NA` 没变即可。

全部完成后：`CHANGELOG.md` 的 `### Changed` 增一条总纲 + 每项一条；`docs/library.md` 的
Module map / Pitfalls 重写对应段落；`README.md` 的示例同步。

## 11. 明确不做

* `CondensedMatrix` 不实现 `MatrixView`：`linkage_inplace` 专用，`notes/design/clust-impl.md`
  也只承诺统一 `ScoringMatrix` 与 `NamedMatrix`。
* `Tree::is_rooted` 的结构启发式（根恰有两个孩子）：doc 已说明多分根会被报为 unrooted，保留。
* `anyhow` 统一错误处理（Newick 入口的 `TreeError` 除外，README 与 `docs/library.md` 已写明
  这个例外）、`#![forbid(unsafe_code)]`、单行英文 doc 风格：保持。
* `Metrics` 的 `#[non_exhaustive]`：保留。它挡的是外部 struct literal 与
  `Metrics { ari: v, ..Default::default() }` 这种函数式更新（doc 已写明）；crate 内不受影响。
  字段改 `Option` 后 `Default` 恰好等于"什么都没算"，是合法状态，`#[derive(Default)]` 继续可用。
* `eval::LabelMap` 不换 `ClusterId`：评估里的标签 `0` 是合法簇，没有"未分配"语义。
* `Partition` 不换成"每叶带簇号的扁平 `Vec`"：`HashMap` + 派生计数已经够用。
* 不引入 `NonZeroU32` 或 `enum ClusterId { Unassigned, Id(NonZeroU32) }`：`as_u32()` +
  `UNASSIGNED` 常量已经表达同一件事，且与输出契约（`ClusterID 0`）一一对应。
* 算法实现与数值结果：不在本次范围，另开审核。

## 12. 需要同步的设计文档

* `notes/design/eval-planned.md` 两处具体错误要一并修：一处是空的代码段
  （"通用评估逻辑沉淀到 ``"，反引号里没有内容，链接丢了）；一处把距离矩阵版写成
  `davies_bouldin_score`，实际函数是 `davies_bouldin_distance_score`（坐标版才叫
  `davies_bouldin_score`）。顺带补一句"表头与指标名列仍由库输出，属稳定输出契约"，
  避免后来者以为呈现层可以拆。
* `notes/design/phylo.md` 早已同步（`Node` 字段可见性、`has_branch_lengths`），无需再改。
* **用户文档里的 `NaN` 叙述全部作废**：`docs/eval.md`（两处 "misleading `NaN` metrics"）、
  `docs/eval-partition.md`（"clear error instead of `NaN` metrics"、"Non-finite metric values
  … emitted as `NA`"），§3 落地后统一改成"算不出的指标是 `None`，文本输出渲染 `NA`"。这些
  句子现在描述的是旧设计，不改就会与签名相反。`docs/library.md` 的 eval 段没有 NaN 叙述，
  不用动；该文件唯一提到 NaN 的是 `Node::set_length` 的归一化，本批保留。
* `cut_dynamic_tree` 的 doc 建议补一句与 R `dynamicTreeCut::cutreeDynamic` 的对应关系
  （`cutree_*` 前缀已废弃，但用户仍会按旧名搜索）。
