# AGENTS.md

本文件是 AI 助手在本仓库工作时的行为准则。所有规则都是硬性要求，除非用户明确覆盖。

## 语言规则

- **与用户交流**：中文
- **本文件**：中文
- **代码注释**（`///`、`//!`、`//`）：英文
- **Git 提交信息**：英文
- **用户文档正文**（`README.md`、`docs/*.md`、`crates/necom-cli/help/*.md`）：英文
- **开发者笔记**（`notes/*.md`）：中文

## 命令执行

- 项目内的常规命令（构建、测试、`git`、读写工作区文件）直接执行，不要申请权限。
- 仅在确实无法在沙箱内完成时才请求批准（访问网络、写入工作区之外、运行 GUI）。

## 核心工作原则

### 编码前先思考

**不要假设。不要隐藏困惑。呈现权衡。**

在实现之前：
- 明确陈述你的假设。如果不确定，就问。
- 如果存在多种理解，把它们都列出来 — 不要默默地选一个。
- 如果有更简单的方法，说出来。必要时提出反对意见。
- 如果有不明白的地方，停下来。指出困惑之处。问。

### 简洁优先

**用最少的代码解决问题。不做任何推测性设计。**

- 不添加未被要求的功能。
- 不添加未被要求的"灵活性"或"可配置性"。
- 不为不可能发生的场景写错误处理。
- 如果你写了 200 行但其实 50 行就够了，重写它。

问自己："资深工程师会觉得这过于复杂吗？" 如果是，简化。

### 精准修改

**只改必须改的。只清理自己造成的混乱。**

编辑现有代码时：
- 不要"改进"相邻的代码、注释或格式。
- 不要重构没有坏的东西。
- 匹配现有风格，即使你不会这样写。
- 如果你注意到无关的死代码，提出来 — 不要删除它。

当你的修改产生了孤立代码时：
- 删除因你的修改而变得未使用的 import/变量/函数。
- 不要删除之前就存在的死代码，除非被要求。

检验标准：每一行改动都应该能追溯到用户的请求。

### 目标驱动执行

**定义成功标准。循环直到验证通过。**

将任务转化为可验证的目标：
- "添加验证" → "为无效输入写测试，然后让它们通过"
- "修复 bug" → "写一个能复现它的测试，然后让它通过"
- "重构 X" → "确保重构前后测试都通过"

对于多步骤任务，陈述简要计划：

```
1. [步骤] → 验证: [检查]
2. [步骤] → 验证: [检查]
```

强有力的成功标准让你可以独立循环。薄弱的标准（"让它能用"）需要不断澄清。

### 分层原则

**复杂逻辑放 `crates/necom/src/`（库的某个模块），`crates/necom-cli/src/cmd_necom/` 保持薄壳。**

- `crates/necom/src/` 下的各模块（`clust/`、`cut/`、`eval/`、`pairmat/`、`phylo/`、`feature.rs`、`linalg.rs`）是算法、数据结构、格式 I/O、共享工具的归宿。
- `cmd_necom/` 仅负责：CLI 参数解析、参数转换、调用 `necom::*`、输出格式化。
- **表格格式的归属**：有文档化列布局的表格输出（`eval` 的指标表、`cut` 的分区表、`mat` 的矩阵格式）属库的格式 I/O，库负责表头与列内容；`cmd_necom/` 的「输出格式化」指选 writer、决定写 stdout 还是文件、打印进度与日志，不重写列的拼装与数值格式。逐行写出的表格（边算边写、行数随输入规模平方增长）用逐行接口，不把整表收集成 `Vec` 再格式化——`eval::format` 的 `tree_pair_header` / `format_tree_pair_row` 与 `pairmat::write_pair_row` 是范例。
- 并发/流式输出这类管道设施（线程池、写线程、channel）属 CLI 层，放 `src/libs/par.rs`，不进库——库不该为它引入 `rayon` 与 `crossbeam-channel`。
- 相对路径解析、路径转 UTF-8 字符串（`absolute_path` / `path_to_str` / `current_exe_string`）属 CLI 层，放 `src/libs/paths.rs`——库收到的是可直接使用的路径。
- 单命令专用的复杂逻辑也放库里的对应模块，即使当前只有一个消费者。
- 命令文件中内联的算法/业务逻辑应回迁到库。
- **校验的唯一来源是库**：库已提供 `XOptions::validate()`、`ensure_*` 或返回 `Result` 的构造器时，CLI 只负责 flag 文案与批量上下文（`Error::context`），不得再实现同一判据。反例：`--same` / `--missing` 的有限性一度只在 CLI 的 4 个命令里查、另外 3 个命令里漏掉。
  **例外**：库的泛型约束表达不了判据时，CLI 的收紧可以保留，但调用点必须注释写明库为什么拦不住。范例：`clust dbscan` / `clust scan-dbscan` 的 `--eps` 有限性检查——`Dbscan<T: PartialOrd>` 能比较零但表达不了 `is_finite`，`--eps inf` 会过库校验并匹配所有点。
- CLI 参数构建器（`clap::Arg` 定义）出现两次即提取到 `src/libs/args.rs`，保证跨子命令的选项名称、短标志、帮助文本、默认值一致。

判断标准：涉及算法、数据结构、复杂流程控制的代码属 `crates/necom/src/`；只是 `clap` 参数 → 调用 → 打印的代码属 `cmd_necom/`。

**已知的边界例外：`nwk` 的节点选择器留在 CLI**（`src/cmd_necom/nwk/common.rs` 的 `match_names` / `match_positions` / `match_nodes_and_lca`）。理由是选择器的输入是 `ArgMatches`，语义是「用户给的 `--node` / `-l` / `-x` / `--no-internal` / `--no-leaf` 如何解释成节点集合」，五个命令对「没给选择器」已有五种策略；库若接管，得先把这些歧义裁决成一条契约，会改变 CLI 输出。**触发条件**：出现第一个非 CLI 消费者（GUI、绑定、脚本库），或 `nwk` 之外出现同类选择需求时，再抽 clap-free 的 `Selector` 到 `phylo::tree::select`。

反例：在 `cmd_necom/foo.rs` 里实现距离计算函数 → 应迁到库的模块里。
正例：`cmd_necom/foo.rs` 只做 `let args = parse(matches); let result = necom::foo::run(args); println!("{result}")`。

> 注："三次相似代码"原则针对的是重复代码的抽象提取，与本节的代码分层无关。

## 硬性要求

- **完成判据**：`cargo fmt`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`RUSTDOCFLAGS="-D warnings" cargo doc -p necom --no-deps` 四者 clean 才算完成。最后一条对应 CI 的 lint job：文档里的 intra-doc link 写错（比如链到未导出的子模块 `crate::eval::format`）在 `clippy` 里完全看不出来，只会在 `cargo doc` 时变成 `unresolved link`，而 CI 是 `-D warnings`，于是 PR 红在最后一步。
- 公共 API（`pub fn` / `pub struct` / `pub enum` / `pub trait`）写一行英文 doc comment；trait 定义或复杂不变量可例外。
- 库（`crates/necom`）的公开函数返回 `crate::error::Result<T>`，错误用 `Error` 的具体变体构造，不拼字符串；CLI（`crates/necom-cli`）仍用 `anyhow::Result` / `anyhow::bail!`，面向终端的错误不需要 typed。
- 不写冗余注释 — 函数名和类型签名已经说明行为时不要画蛇添足。
- 不用 `unsafe`。
- 尺寸与索引算术用 `checked_*`：`size * (size - 1) / 2` 这类在超大输入上会 debug panic、release 回绕。`pairmat::condensed::condensed_len` 是范例——先 `checked_mul` 再用，`None` 向上翻成 `Error::InvalidParameter`（无法返回错误的地方，如 `CondensedMatrix::new`，则给出说明原因的 panic）。
- CLI 的 I/O 错误由 `libs::io::reader` / `writer` 统一补路径（`cannot open {path} for reading`），**新调用点不要再包一层 `.with_context()`**；只有 `reader` / `writer` 之外的打开动作（如直接 `File::open`）才需要自己补。
- 同一模式出现三次再抽象；不为"可能"的未来需求设计。
- 不写半成品：stub / TODO 必须带明确后续。

## 禁止

- 不引入新依赖，除非用户明确要求（现有依赖见"依赖"）。
- 默认不主动 `git commit` / `git push`，只有用户明确要求时才提交。
- 不写反向兼容的 shim（rename `_vars`、re-export 旧类型等）。
- 不提交临时的规划 / 草稿文件：一次性的 TODO、排期、审核笔记只服务当前对话，留在工作区供参考，不进 git。
- 不碰版本号与发版机制：不改 `Cargo.toml` 的 `version`、不改 CHANGELOG 的版本标题、不改 `release.toml`、不建议"应该发哪个版本"、不动 tag。版本号与 tag 由用户用 `cargo release` 统一处理，tag 形如 `v<version>`（两个 crate 共用，见 `release.toml` 的 `tag-name`）是预期结果，不需修正。除非用户在本轮对话中明确要求，否则连提醒都不必。

## 项目概览

**当前状态**：活跃开发中 | **主要语言**：Rust | **版本与 MSRV**：以 `Cargo.toml` 为准（`workspace.package.version`、`rust-version`）

**目录约定**：被 `.gitignore` 完全忽略的目录（`target/`、`ref/`、`.screenshots/`、`.idea/`、`.trae/`）不是本项目的一部分，只作参考资料。

`necom` 是聚焦**聚类、距离矩阵与系统发育树**的命令行工具集，名字由三个命令族 NWK / CLUST / MAT 拼成。

- `necom clust` — 扁平聚类与建树：`cc`、`dbscan`、`hier`、`k-medoids`、`mcl`、`nj`、`scan-dbscan`、`upgma`
- `necom cut` — Newick 树切割为扁平分区：`simple`、`dynamic`、`hybrid`、`scan-simple`、`scan-dynamic`
- `necom eval` — 聚类/分区评估：`compare`、`partition`、`replicate`
- `necom mat` — 距离矩阵处理：`compare`、`format`、`from-vector`、`subset`、`to-pair`、`to-phylip`、`transform`
- `necom nwk` — Newick 操作与可视化：`stat`、`distance`、`reroot`、`prune`、`label`、`order`、`indent`、`comment`、`rename`、`replace`、`subtree`、`topo`、`to-dot`、`to-svg`、`to-tex`
- `necom pl condense` — 基于分类学的树压缩流程

两个 crate（均 `publish = true`）：`crates/necom`（核心算法库）、`crates/necom-cli`（`necom` 二进制）。

## 构建与测试

```bash
cargo build                                    # 开发构建
cargo build --workspace --release              # 发布构建（lto = true，较慢）
cargo test --workspace                         # 全部测试
cargo test --workspace -- --test-threads=1     # 与 CI 一致
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt
cargo bench -p necom --bench hier_benchmark    # criterion 基准（harness = false）
```

- 工具链由 `rust-toolchain.toml` 固定为 stable + `rustfmt` / `clippy` / `rust-src`。
- `rustfmt.toml`：`max_width = 89`；缩进 4 空格、LF、UTF-8（`.editorconfig`、`.gitattributes`）。
- 测试会写临时文件；CI 用 `--test-threads=1`，本地遇到偶发失败先按单线程复跑确认是否为并发干扰。
- Windows 上若 `%TEMP%` 对测试进程不可写（沙箱、受控目录 ACL），`tempfile` 会成批报 `PermissionDenied`，本机实测 65 个测试一起红——不是代码缺陷，别去改测试。把临时目录指到工程内即可：

  ```bash
  mkdir -p target/tmp
  TMP="$(cygpath -w target/tmp)" TEMP="$(cygpath -w target/tmp)" cargo test --workspace --locked
  ```

  路径必须是 Windows 形式（`C:\...`）；Git Bash 里 `$PWD` 展开成 `/c/...`，Windows 程序不认，会静默回落 `%LOCALAPPDATA%\Temp` 继续失败。
- CI（`.github/workflows/build.yml`）覆盖：三平台（Linux/macOS/Windows）`cargo test --locked -- --test-threads=1`、`cargo fmt --all --check` + `clippy -D warnings`、`RUSTDOCFLAGS="-D warnings" cargo doc --locked -p necom --no-deps`（断链即红）、以及 MSRV 检查（版本见 `Cargo.toml` 的 `rust-version`）。`publish.yml` 在 `v*` tag 上先跑测试再打包三平台二进制。
- `Cargo.lock` **提交进仓库**（workspace 产出二进制）；CI 全部命令带 `--locked`，本地要复现 CI 结果时也加 `--locked`，改依赖后必须同步提交 lock，否则 CI 直接失败。
- CI 的 `setup-rust-toolchain@v2` **默认**把 `build.warnings` 设为 `deny`（任何警告都让 job 失败，且不失效缓存，所以几十秒内就红）。本项目显式设成 `build-warnings: warn`：`build.warnings` 覆盖**所有** crate，依赖的 future-incompat 通知（如 `proc-macro-error2`）我们改不了，不该拦 CI；自己代码的严格性由 lint job 的 `clippy -- -D warnings` 保证。依赖这类通知时的处理：`cargo report future-incompatibilities` 找到源头，升级到去掉该依赖的版本。
- 文档：`bash scripts/build-docs.sh` 先把 `README.md` 同步成 `docs/README.md`，再 `mdbook build`；本地预览用 `mdbook serve`。
- 发版：`release.toml` 由 `cargo-release` 使用；打 tag 触发 `publish.yml` 产出三平台二进制。完整步骤见 `notes/RELEASING.md`。

## 架构

### 源代码组织 (Workspace)

- **依赖声明**：`[workspace.dependencies]` 只是版本表，条目要经 `foo.workspace = true` 才进入某个 crate 的依赖图。只有**两个以上 crate 都声明**的依赖放这里（如 `log`、`tempfile`），只被一个 crate 用的直接写在该 crate 的 `[dependencies]` 里——否则读依赖要翻两个文件。改完用 `cargo tree -p <crate> --depth 1` 复核归属。
- **`crates/necom/`** — 核心算法库。
  - **`src/lib.rs`** — 库入口，声明 `pub mod clust / cut / error / eval / feature / linalg / pairmat / phylo / scan;`。下游直接 `use necom::clust::...`。`clust` / `cut` / `eval` / `pairmat` 的**子模块私有**，公开符号只在根 re-export（`cut::scan` 是唯一例外，按模块 doc 声明保留深路径；`MAX_SCAN_STEPS` 定义在 `necom::scan`，`cut::scan` 只是兼容 re-export）。`phylo` 与 `phylo::tree` 的子模块反过来是**公开 API**——`tree/mod.rs` 的模块 doc 明确承诺不会在没有弃用窗口的情况下转私有，CLI 也直接调 `phylo::tree::ops::…`；`phylo` 里唯一的私有子模块是 `split`，只在根 re-export `Split`。`scan` 是顶层模块，不依赖 `cut` / `clust`——`clust` 反向依赖 `cut` 的环就是靠它断掉的。
  - **`src/` 下的模块** — 库的全部实现，没有中间层目录；新增模块要同时加进 `lib.rs` 的 `pub mod` 列表与 crate 文档的模块表：
    - **`clust/`** — 聚类与建树。`hier.rs`（NN-chain 层次聚类）、`dbscan.rs`、`scan_dbscan.rs`（`scan-dbscan` 的 eps 扫描与指标表）、`mcl.rs`、`k_medoids.rs` + `medoid.rs`、`nj.rs`、`upgma.rs`、`format.rs`；`mod.rs` 里的 `connected_components` 实现 `cc`。
    - **`cut/`** — 树切分。`method.rs`（`Method` 与名称表）、`simple.rs`、`dynamic.rs`、`hybrid.rs`、`scan.rs`、`inconsistent.rs`、`clade.rs`、`link.rs`、`partition.rs`（分区表示与输出）。
    - **`error.rs`** — 全库唯一的 `Error` 与 `Result<T>`，由 `lib.rs` 在根 re-export；公开函数只返回它，错误用具体变体构造，不拼字符串（`phylo/error.rs` 的 `TreeError` 是唯一的底层语法错误类型，经 `Error::Parse` 上抛）。
    - **`eval/`** — 评估指标。`pairwise.rs`（`evaluate` / `Metrics`：ARI、AMI、V-Measure）、`distance.rs`（silhouette、dunn、c-index、gamma、tau）、`coordinates.rs`（Davies-Bouldin、Calinski-Harabasz、PBM、Xie-Beni、Wemmert-Gancarski）、`partition.rs`（分区加载与格式）、`format.rs`（指标名与行输出）。
    - **`phylo/`** — 系统发育核心。`node.rs` / `parser.rs`（Newick）/ `error.rs` / `taxonomy.rs` / `condense.rs`（分类学压缩，`pl condense` 的库侧）/ `cmp.rs`（`TreeComparison`，Robinson-Foulds 等）/ `split.rs`（`Split` 二分划分；模块私有，仅在根 re-export）；`tree/` 下 `ops.rs` / `algo.rs`（节点操作与算法）、`traversal.rs` / `query.rs`（遍历与 LCA/路径/距离/单系性）、`stat.rs` / `balance.rs` / `distance.rs` / `support.rs`、`io/`（`newick.rs`、`dot.rs`、`svg.rs`、`forest.rs`、`visual.rs`、`util.rs`）。
    - **`pairmat/`** — 配对距离矩阵。`named.rs`（`NamedMatrix`）、`condensed.rs`、`output.rs`、`scoring.rs`、`transform.rs`。
    - **`feature.rs`** — `FeatureVector`，`mat from-vector` 与 `eval` 坐标指标共用的输入类型。
    - **`linalg.rs`** — 线性代数与距离辅助。
- **`crates/necom-cli/`** — 命令行工具。
  - **`src/necom.rs`** — bin 入口（`[[bin]] name = "necom"`），负责 `clap` 解析与分发。
  - **`src/cmd_necom/`** — 命令实现：`clust`、`cut`、`eval`、`mat`、`nwk`、`pl`，每个文件只做参数解析 → 调用库 → 输出。
  - **`src/libs/`** — CLI 内部的共享工具，不属任何命令族：`args.rs`（跨子命令的 `clap::Arg` 构建器）、`io.rs`（用户路径与 `"stdin"` / `"stdout"` 到流的转换）、`matrix.rs`（`mat` 四个命令的 PHYLIP / pair 输入分派，及被忽略 flag 的警告）、`par.rs`（写线程 + rayon 池 + 成对迭代，`mat from-vector` 用）、`err.rs`（`anyhow::Error` → `necom::Error` 的唯一转换点，给要求回调返回 typed error 的库入口用）、`paths.rs`（路径工具）。`par.rs` 依赖 `rayon` / `crossbeam-channel`，不进 `crates/necom/`。
  - **`src/assets/template.tex`** — `nwk to-tex` 的 LaTeX 模板。
  - **`help/`** — 每个子命令的 `--help` after_help 文本（`include_str!` 内嵌）。**唯一手写源**，随 crate 一起发布；`docs/help/` 是构建时生成的镜像。
  - **`tests/`** — 集成测试与测试数据。
- **`crates/necom/benches/`** — `criterion` 基准（目前 `hier_benchmark.rs`）。

## 命令结构 (Command Structure)

每个命令在 `crates/necom-cli/src/cmd_necom/<category>/` 下作为独立模块实现，包含两个公开函数：

1. **`make_subcommand`**：返回 `clap::Command`。
   - 用 `.about(...)` 写第三人称单数的简短描述。
   - 用 `.after_help(include_str!("../../../help/<category>/<cmd>.md"))` 引入详细文档（三层 `..` 到 crate 根；help 必须在 crate 内，否则 `cargo package` 后编译失败）。
   - 分组命令（`clust`、`cut`、`eval`、`mat`、`nwk`、`pl`）的 `mod.rs` 同样在 `cmd_necom/<category>/` 下，深度一致，用 `.after_help(include_str!("../../../help/<cmd>.md"))`。
2. **`execute`**：接收 `&clap::ArgMatches`，返回 `anyhow::Result<()>`。

## 依赖

- **库（`crates/necom`）**：`nom`（Newick 解析）、`petgraph`（图）、`indexmap`（保序名称→id）、`wide`（SIMD，取代了旧的 `portable_simd`）、`fixedbitset`、`rand`、`log`、`regex`。库不依赖 `clap`，不依赖 `anyhow`（错误类型是 `necom::Error`），也不带线程池（`rayon` / `crossbeam-channel` 只属 CLI）。
- **CLI（`crates/necom-cli`）**：`clap`（`cargo` feature）、`env_logger`、`rayon` + `crossbeam-channel`（`src/libs/par.rs` 的写线程与线程池）、`log`、`regex`、`anyhow`。
- **测试/基准**：`assert_cmd`、`rand`（dev）、`criterion`、`tempfile`（dev）。

## 参数命名 (Option Naming)

规则全文与理由见 `notes/design/cli-args.md`，这里只列改代码时要守的条目：

- **一个概念一个名字**：`--format` 只指扁平布局，方阵是 `--matrix-format`，分区读取是 `--partition-format`；选算法/口径一律 `--method`。
- **长名与行为同向**：删除、排除、关闭写进名字（`--no-internal` / `--no-leaf`），不靠 help 首句补救。
- **短标志的单位是一级子命令**（`nwk`、`mat`…），不是二级命令，也不是整个 CLI；跨族可复用字母。
- **每个选项都要有短标志**：族内顺序为词首小写 → 词首大写 → 空闲字母；`no-` 前缀不算词首。唯一例外 `nwk stat --style`，新增例外先改 `cli-args.md`。
- **`-l` 全族留给 `--name-list`**，`--lca` / `--lax` 不加字母。
- **不留隐藏别名**：改名即断，旧名报 `unexpected argument`，迁移靠 `CHANGELOG.md` 的「旧 → 新」表。
- **无效组合要么 warn 要么 bail**：结果仍可用就 warn（`--same` 配 PHYLIP、`--root` 配选择器），写不出合法输出就 bail 且不创建/截断输出文件。
- 加选项或改名后：跑 `short_flags_are_unique_within_each_command_family`（`crates/necom-cli/src/necom.rs`），同步 `docs/cli.md`、`CHANGELOG.md` 与相关 `help/*.md`，并加一条断言旧名被拒的测试。

## 帮助文本规范 (Help Text Style Guide)

### Rust 实现规范

- **`about`**：第三人称单数动词，简要描述操作。
- **`after_help`**：`include_str!` 引入 `help/<category>/<cmd>.md`（分组命令为 `help/<cmd>.md`）。
- **Arguments**：
  - **Input**：单文件用 `infile`，多文件用 `infiles`；支持 `stdin` 的命令在帮助里注明。
  - **Output**：`outfile`（`-o`, `--outfile`）。

### 文档内容规范

所有帮助文档（`crates/necom-cli/help/**/*.md`）遵循统一风格：

1. **简述**：标题后紧跟功能描述，不超过两行。
2. **分节结构**（按顺序）：
   - **Behavior**（可选）：核心行为说明。
   - **Input**：输入源说明。
   - **Output**（如适用）：输出说明。
   - **Notes**：以 `* ` 引导的要点。
   - **Examples**：使用示例。
3. **节标题格式**：`Section Name:`（首字母大写、后跟冒号），**不要**用 Markdown 的 `##`；**不要**写 `Usage:` / `Options:`（由 `clap` 生成）。
4. **内容格式**：
   - 无序列表用 `* `，子项用 `    * `（4 空格缩进）。
   - 代码示例用 4 空格缩进；含反斜杠续行的多行命令可用围栏代码块。
   - 参数引用用反引号，如 `` `--header` / `-H` ``。
5. **Examples**：编号列表（`1. `、`2. `），末尾不加句号；命令行 3 空格缩进并用反引号包裹。

### 文档联动

- 新增/删除子命令要同时更新 `docs/SUMMARY.md`，否则 mdBook 目录会漏。
- `docs/README.md` 是 `README.md` 的同步产物（去掉 `docs/` 链接前缀），**不要手改**；改 `README.md` 后跑 `bash scripts/build-docs.sh`。
- `docs/help/` 是 `crates/necom-cli/help/` 在构建 mdBook 时的镜像，已在 `.gitignore` 中，**不要手改**；同时它让 `docs/SUMMARY.md` 的链接在书里仍然可用。改 help 文本请改 `crates/necom-cli/help/`。
- `docs/<cmd>.md` 是用户向的详细说明（英文），`crates/necom-cli/help/<category>/<cmd>.md` 是 `--help` 的 after_help 文本，两者不重复。

## 测试约定

- 集成测试位于 `crates/necom-cli/tests/`，命名 `cli_<category>_<subject>.rs`（如 `cli_cut_scan_dynamic.rs`、`cli_eval_partition_batch.rs`、`cli_nwk_writer_validation.rs`）。
- 测试数据放在 `tests/<category>/`（`clust`、`cut`、`eval`、`mat`、`newick`、`pipeline`、`scipy`）；`tests/scipy/` 存放与 scipy 对照的数据。
- **推荐使用 `NecomCmd`**（`tests/common/mod.rs`）：`NecomCmd::new().args(&[...]).run()` 返回 `(stdout, stderr)`，需要 stdin 时用 `.stdin(...)`。
- 必须用 `assert_cmd` 定位二进制，以兼容自定义构建目录。
- 测试函数**不需要**返回 `anyhow::Result<()>`，也不需要以 `Ok(())` 结尾。
- **稳定性原则 (Zero Panic)**：任何用户输入（畸形数据、二进制文件）都不应导致 Panic，必须捕获并返回友好错误。
- **随机测试**：`crates/necom/tests/` 有 `roundtrip.rs`（Newick 与矩阵的往返性质）与 `robustness.rs`（对抗输入只要不 panic 就算过）。两者都用 `StdRng::seed_from_u64` 定种子，失败信息带 seed 与触发输入，按 seed 重跑即可复现；生成器直接产文本而不是先建对象，否则往返会退化成恒等式。**不要**为它们引 `proptest` 或 `cargo-fuzz`：后者的 nightly + sanitizer 会跟 `rust-toolchain.toml` 的 stable 打架，而这里不需要自动收缩（种子即最小复现）。
- 两个深递归用例（`cli_nwk_boundary.rs` 的 `command_deep_tree_indent_no_panic`、`command_deep_tree_to_svg_no_panic`）用 `cfg_attr(target_os = "windows", ignore = ...)` 跳过：Windows 默认栈小，递归写出会溢出，这是取舍不是漏测。若 CI 加 Windows runner，在 job 里显式排除或调栈，别直接删 `ignore`。
- **基准测试**：性能敏感改动（SIMD 化、热路径算法替换）必须先写基准确定基线（`crates/necom/benches/`，`criterion`）；纯功能新增只需正确性测试。`cargo test` 不跑 `harness = false` 的 bench，`clippy --all-targets` 会编译它。

## 开发工作流

### 新增子命令

1. 在 `cmd_necom/<category>/<cmd>.rs` 实现 `make_subcommand` + `execute`；复杂逻辑放库模块。
2. 在 `<category>/mod.rs` 声明模块，并在父命令的 `make_subcommand` 里 `.subcommand(...)` 注册。
3. 在 `necom.rs` 的 `after_help` 命令清单补一行。
4. 新增 `crates/necom-cli/help/<category>/<cmd>.md`，并在 `docs/SUMMARY.md` 加条目。
5. 需要用户向说明时补 `docs/<cmd>.md`。
6. 新增 `tests/cli_<category>_<subject>.rs` 与 `tests/<category>/` 数据。

## 文档与笔记

- **`docs/`**：用户向文档（英文），由 `book.toml` 组成 mdBook 站点（`src = "docs"`），入口 `docs/SUMMARY.md`。目录内每个 md 都会出现在站点里，维护者向文档不放这里。
- **`notes/`**：开发者向笔记（中文）。`notes/design/README.md` 是索引。
  - **一次性草稿不入库**：规划 / 排期 / 审核类临时文件留在工作区，不 `git add`；只有 `notes/design/` 下的正式设计笔记才入库并登记到索引。下面三份是长期参考文档，随仓库走。
  - **`dependencies.md`**：依赖与 `Cargo.lock` 策略（为什么提交 lock、升级节奏、何时改回不入库）。
  - **`lessons.md`**：踩过的坑与量出来的判据，按 `item N` 追加不重排，带"来源"标注区分本项目与兄弟项目。改到相关模块前扫一遍索引。
  - **`RELEASING.md`**：发版手册（中文，命令与输出保持原文），放在 `notes/` 顶层、不进 mdBook。
  - **已冻结**：`phylo.md`（`phylo` 架构规范）、`cli-args.md`（CLI 参数命名规范）、`clust-impl.md`（`clust` 内存布局与算法）、`denied.md`（已决策不实现的功能、不引入的统一开关，以及特意保留的重复实现）。
  - **草稿**：`eval-planned.md`（尚未实现的 `eval tree` / `eval quartet` 设计稿；`partition` / `compare` / `replicate` 已实现）、`eval-boot.md`（bootstrap p-value 设计稿）。
- 提新功能前先看 `notes/design/denied.md`，避免重复讨论已否决的方案。
- `notes/design/` 下新增笔记要登记到 `notes/design/README.md` 的对应分区。
- 引用代码写"文件 + 符号名"，不写行号。
- 模块级 `//! # Example` 是公开模块的门槛（API Guidelines C-EXAMPLE），示例要能跑（doctest）；`phylo` 的四个子模块已补齐，新增公开模块照此办理。
- 改了行为、参数或输出，同步更新对应的 `crates/necom-cli/help/*.md` 与 `docs/*.md`。

### 数字与计数

会在改动后变化、且只能靠清点或计算得到的数字，只在单一来源维护，不在文档里复述：

* **版本号**：唯一来源是 `Cargo.toml` 的 `[workspace.package] version`；`Cargo.lock` 由它生成，`README.md` 的 `Current release:` 行与 `CHANGELOG.md` 标题由 `cargo release` 自动改写。`AGENTS.md`、`notes/*.md`、`docs/*.md` 不写具体版本号，需要时写「见 `Cargo.toml`」。
* **MSRV**：唯一来源是 `Cargo.toml` 的 `rust-version`；`README.md` 的 MSRV 徽章是静态的，改版本时手工同步这一处，不再新增同类徽章。
* **计数**：测试 / doctest / 基准数量、子命令数、模块数、文件数、行数、覆盖率，一概不写进文档；用「全部通过」这类定性表述代替，具体数值以运行输出为准。
* **例外**：`CHANGELOG.md`、审计与复现记录里的版本号是历史快照，记录当时的状态，不要求跟随更新。

## Git 工作流

- 主分支为 `master`（CI 与 README badge 均指向 `master`）。
- **默认不主动 commit / push**，除非用户明确要求。
- 提交前：`cargo fmt` + `cargo clippy --workspace --all-targets -- -D warnings` + `cargo test --workspace` + `RUSTDOCFLAGS="-D warnings" cargo doc -p necom --no-deps`，再 `git status` 检查无 `target/`、`.screenshots/`、临时文件。改了 doc comment 时最后一条必跑——CI 的 lint job 会因一个写错的链接整条变红。
- 提交信息英文，聚焦"为什么"，一条提交只做一件事。
- 换行统一 LF（`.gitattributes`：`* text=auto` + `* eol=lf`）。
- 不改写 Git 历史、不 force-push，除非用户明确要求。
