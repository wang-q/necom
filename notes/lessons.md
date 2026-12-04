# 工程教训

本文件只记**踩过一次、不能再踩**的东西，以及**换了环境就会重新踩**的东西。它不是设计文档，
也不是待办：解释"这里为什么长这样"的去处是 [`design/`](design/README.md)，
发版步骤去 [`RELEASING.md`](RELEASING.md)，依赖策略去 [`dependencies.md`](dependencies.md)。

读法：接手或改到相关模块前扫一遍索引；踩到新坑时按下面的格式追加，不重排、不复用编号。

## 约定

- **编号只追加**：`item N` 一旦分配就不动。插在中间会让所有外部引用（提交信息、issue）失效。
- **编号与位置不一致是正常的**：正文按主题分组，编号按引入顺序分配。找某一条查索引表，
  不要顺着正文数。
- **每条固定四段**：现象 / 根因 / 修法 / 回归。没有"回归"的教训等于没修——下次改回去没人拦。
- **来源标注**：`[本项目]` 是在这个仓库里真实发生过的；`[借自 xxx]` 是兄弟项目已经踩过、
  结论可以直接照搬的，出处写在条目里（那些文件不在本仓库，所以不给链接）。
- **不写会变的数字**：见 `AGENTS.md` 的「数字与计数」。历史快照例外，写明"当次"。

## 索引

| # | 教训 | 分类 | 来源 |
|---:|---|---|---|
| 1 | 断言错误文案 = 借了一笔迟早要还的债 | 测试与验证 | 本项目 |
| 2 | 测试要有牙：改坏实现，看它变不变红 | 测试与验证 | 本项目 |
| 3 | 生成器不许复用被测逻辑 | 测试与验证 | 本项目 |
| 4 | 随机测试用定种子，别急着引 proptest | 测试与验证 | 本项目 |
| 5 | `Display` 已含原因时不要覆盖 `source()` | 错误与 API | 本项目 |
| 6 | 反向 `From<anyhow::Error>` 会让依赖变双向 | 错误与 API | 本项目 |
| 7 | 写 `String` 不可能失败，formatter 不该返回 `Result` | 错误与 API | 本项目 |
| 8 | 尺寸算术会静默回绕，且比 panic 更危险 | 错误与 API | 本项目 |
| 9 | `cargo publish --dry-run` 会复用 registry 里的旧副本 | 发布与打包 | 本项目 |
| 10 | `cargo package --list` 永远成功，不是判据 | 发布与打包 | 本项目 |
| 11 | yanked 只警告不失败，"无关漂移"可能是修复 | 发布与打包 | 本项目 |
| 12 | `cargo audit` 拉不动库时，换 git 命令行来拉 | 发布与打包 | 本项目 |
| 13 | 沙箱里 `%TEMP%` 不可写，测试会成批假失败 | Windows 与沙箱 | 本项目 + dkrev |
| 14 | Git Bash 的 `$PWD` 不是 Windows 路径 | Windows 与沙箱 | 本项目 |
| 15 | `error deleting lock file ... os error 5` 多半是噪音 | Windows 与沙箱 | 本项目 + helixplay |
| 16 | 生成物与源文件会悄悄漂移 | 文档与仓库 | 本项目 |
| 17 | 删掉文件后，别人拿它当例子的句子会变成空话 | 文档与仓库 | 本项目 |
| 18 | rustdoc 的短路径链接在模块文档里会解析失败 | 文档与仓库 | 本项目 |
| 19 | 文档里"已经配好了"的陈述，写的时候跑一遍 | 文档与仓库 | 借自 helixplay |
| 20 | 跨语言文本 golden 存 LF + UTF-8，比较前归一 | 测试与验证 | 借自 dkrev |
| 21 | 判据定下之后，要对全部场景跑一遍 | 测试与验证 | 借自 helixplay |
| 22 | 什么时候才配开一个新 crate | 结构与依赖 | 借自 helixplay |
| 23 | 性能只拿 release 对 release 比 | 测试与验证 | 借自 dkrev |
| 24 | 先让判据变准，不要用强制绕过 | 测试与验证 | 借自 dkrev |
| 25 | 换行归一：库里早就对了，脏的是工作区 | Windows 与沙箱 | 本项目 |
| 26 | 注释说"库已经校验了"，先去看库代码 | 分层与契约 | 本项目 |
| 27 | CLI 兜底的校验，是库契约缺口的位置标记 | 分层与契约 | 本项目 |
| 28 | 先写表头再逐行算，失败就留半截文件 | 分层与契约 | 本项目 |
| 29 | 批量模式的错误不带上组名，等于没报 | 分层与契约 | 本项目 |
| 30 | 扫描区间的上限要数展开后的阈值，不是步数 | 分层与契约 | 本项目 |
| 31 | `Vec::remove(i)` 越界 panic，`get(i)` 挡不住 | 错误与 API | 本项目 |
| 32 | 反查 condensed 索引：浮点开方加截断，在上限附近算错行 | 错误与 API | 本项目 |
| 33 | 换错误变体 = 换用户可见文案 | 错误与 API | 本项目 |
| 34 | 同一个"缺失"有两种拼写，走两条完全不同的路径 | 文档与仓库 | 本项目 |
| 35 | clap 的 `default_value` 让 `contains_id` 恒真 | 分层与契约 | 本项目 |
| 36 | 读入入口变严格后，下游"空输入算成功"的分支成了死代码 | 分层与契约 | 本项目 |
| 37 | 有限输入平方后溢出：`inf - inf` 被 `.max(0.0)` 吞成 0 | 错误与 API | 本项目 |
| 38 | 多输入命令的 `stdin` 守卫，只修一个命令族会漏 | 分层与契约 | 本项目 |
| 39 | 同一个"重复名的唯一匹配"，两条路径给了相反答案 | 分层与契约 | 本项目 |
| 40 | 入口校验与 `debug_assert` 在同一个 profile 里互相顶 | 测试与验证 | 本项目 |

## A. 测试与验证

### item 1 — 断言错误文案 = 借了一笔迟早要还的债

**现象**：把 `anyhow` 换成 typed error 之后，六个测试一起红。它们都没在查行为，而是在查
`err.to_string().contains("...")`。消息改一个字就挂，改了实现没改行为也挂。

**根因**：错误消息是给人看的，不是契约的一部分。把它写进断言，等于把文案冻结成 API。

**修法**：断言变体，不断言句子——`matches!(&err, Error::DuplicateName { kind, name } if ...)`。
只有在消息本身就是交付物的地方（CLI 的 stderr）才断文本，且断的是**结构性片段**
（`cannot open` + 路径），不是整句。

**回归**：`crates/necom/tests/api_assertions.rs` 用变体匹配；CLI 侧那条 I/O 断言同时查
`cannot open` 和路径本身。

### item 2 — 测试要有牙：改坏实现，看它变不变红

**现象**：新写的随机往返测试第一次跑就全绿。全绿有两种可能：实现是对的，或者测试根本没在测。
分不出来。

**根因**：「测试通过」不提供信息，除非你知道它在什么情况下会失败。

**修法**：故意改坏实现，确认测试变红，再改回来——这是变异测试的手工版，一分钟就能做完。
当次做了两次：把 `quote_label` 的判定改成恒假（引号测试红）、把长度输出改成 `{:.2}`
（往返测试在 seed 0 就红，并且打印出了触发输入）。第二次尤其关键，它证明生成器能抓到
**精度丢失**而不只是语法错。

**回归**：改 `to_newick` 的写出逻辑之后，手动跑一次 `--test roundtrip`，别只看全绿。

### item 3 — 生成器不许复用被测逻辑

**现象**：往返测试的第一版是「生成一棵树 → 序列化 → 解析 → 再序列化 → 比较」。它永远通过，
因为两边是同一条代码路径。

**根因**：拿被验证的实现去生成期望值，断言退化成恒等式。

**修法**：生成器**直接产出 Newick 文本**，让解析器去承担不确定性。引号和 NHX 这类
"writer 和 parser 必须约定同一套转义"的地方，不用生成器，改用手写字面量——让生成器复刻
`quote_label` 等于用被测逻辑测被测逻辑。

**回归**：`crates/necom/tests/roundtrip.rs` 的生成器只吐文本；引号条目是常量字符串。

### item 4 — 随机测试用定种子，别急着引 proptest

**现象**：需要随机输入时，第一反应是加 `proptest` 或 `cargo-fuzz`。

**根因**：`cargo-fuzz` 要 nightly 的 sanitizer，而 `rust-toolchain.toml` 钉在 stable——
这个 job 会是最先腐烂的那个。`proptest` 的卖点是自动收缩，但这里的失败信息里已经带了
seed、尺寸参数和触发输入，收缩没有额外价值。

**修法**：`StdRng::seed_from_u64`，失败时把 seed 和输入打进 `panic!`。种子即最小复现，
`cargo test --test robustness` 重跑一次就够。

**回归**：`AGENTS.md` 的测试约定里写了"不要为这两个目标引 `proptest` / `cargo-fuzz`"。

### item 20 — 跨语言文本 golden 存 LF + UTF-8，比较前归一 `[借自 dkrev]`

**现象**：同一份 golden 在 Linux 上过、Windows 上第一批用例就 diff 出满屏 `\r`；带非 ASCII
名字的行还会抛编码错误。

**根因**：对拍脚本把「平台默认编码 / 行尾」当成了工具输出的一部分。Windows 控制台是
cp936/cp1252 + CRLF，而 Rust 的 `println!` 只写 `\n`。

**修法**：夹具一律存 LF + UTF-8；比较前统一做一次 `\r\n → \n`；生成端固定
`PYTHONIOENCODING=utf-8`。不要把「Windows 默认」写进断言。

**回归**：本仓库目前没有跨语言对拍，但 `.gitattributes` 已经是 `eol=lf`——新增夹具和
任何写文件的测试都按这条走。

**出处**：dkrev `docs/LESSONS.md` item 82。

### item 21 — 判据定下之后，要对全部场景跑一遍 `[借自 helixplay]`

**现象**：定了一条判据（"叠起来只剩一张图就不该播放"），只用在被投诉的那一屏，另外四屏
照旧。用户第二次说同样的话才发现。

**根因**：改一屏的收尾是"测试全绿 + 截图好看"，这个局部最优点不会提醒你旁边还有四屏。

**修法**：定下判据就顺手对全部场景跑一遍，留一张清单：谁该命中、谁不该、凭什么。
能自动化的部分写成一对测试，而不是靠记忆。

**回归**：本仓库的对应物是"改了行为要扫全部子命令"——`crates/necom-cli/help/*.md` 与
`docs/*.md` 里同一个概念往往有五六处表述，改一处等于制造五处谎言。

**出处**：helixplay `docs/LESSONS.md` §27。

### item 23 — 性能只拿 release 对 release 比 `[借自 dkrev]`

**现象**：debug 测出 4.98 ms、release 6.23 ms，看起来"release 更慢"。实际差的是负载与重试，
不是代码。

**根因**：debug 构建下不同代码路径的相对开销和 release 完全不同，跨 profile 比较没有意义。

**修法**：性能结论只用 `cargo bench`（本仓库是 `crates/necom/benches/`，criterion）或
`--release` 二进制；把重试、IO 等待从计时里剔出去。

**回归**：`AGENTS.md` 的「基准测试」条：性能敏感改动先写基准定基线。

**出处**：dkrev `docs/LESSONS.md` item 43。

### item 24 — 先让判据变准，不要用强制绕过 `[借自 dkrev]`

**现象**：一个"强制读档"开关让流程在状态没变时提前返回，看起来成功、实际没读。

**根因**：判据不准（"等它变成已加载"在同状态下本来就为真），于是加了个开关绕过判据。

**修法**：删掉开关，先把判据改准。绕过手段会把"判据不准"这个真问题永久藏起来。

**回归**：本仓库对应的是"容忍畸形输入"的开关（`from_pair_scores_reader` 的宽容模式）。
它是有意的产品决策，写进了文档；但**新增**宽容行为时要先问是不是在绕开一个本该报的错。

**出处**：dkrev `docs/LESSONS.md` item 41。

### item 40 — 入口校验与 `debug_assert` 在同一个 profile 里互相顶

**现象**：`clust hier` 的两条"永不与自身合并"测试，在 debug 下只能靠 `should_panic` 证明
`debug_assert` 会响；"不自合并"这半段实际上只在 release 下跑过。默认 `cargo test` 里这条不变量
没有覆盖，看起来却是绿的。

**根因**：入口校验把 inf 拦在门外之后，要绕过它造出自合并，第一次 Lance–Williams 更新就必然是
`inf - inf`，`debug_assert` 先响。两道防御守同一件事，谁在前谁把测试吃掉；而 `should_panic`
只证明"断言会响"，不证明"结果对"。

**修法**：认下这个取舍，在测试注释里写明"入口校验会先拒掉这类输入，这条测的是防御层"，
别把断言响了当成不变量成立。想两个 profile 都覆盖只有两条路：把 `debug_assert` 挪成循环结束后
检查"没有一步的两个 cluster 相同"，或者把这两条测试纳入 `cargo test --release` 的常规检查。
本仓库选后者：`cargo test --release -p necom --lib -- clust::hier`。

**回归**：需要 release 才生效的用例在注释里点名跑法；只写 `#[test]` 就以为覆盖了，是这类坑的起点。

## B. 错误与 API

### item 5 — `Display` 已含原因时不要覆盖 `source()`

**现象**：`necom nwk stat bad.nwk` 先打印
`Parse error ... <snippet>`，再在 `Caused by:` 里把同一段重复一遍。

**根因**：`Error::Parse(TreeError)` 的 `Display` 已经把 `TreeError` 的完整报告拼进去了，
同时又实现 `source()` 返回那个 `TreeError`。anyhow 的 `Debug` 会顺着 source 链再打一次。

**修法**：二选一，不能都要。这里选"`Display` 是完整报告、`source()` 保持 `None`"，
理由写进了 `crates/necom/src/error.rs` 的 doc：调用方要拿内层错误，`match Error::Parse` 就行，
不必走 source 链。反过来（`source()` 有值、`Display` 只写高层）也成立，但那样库的
`Display` 就不再是自足的。

**回归**：`crates/necom/tests/api_assertions.rs` 断言 `Error::Parse` 保留 `TreeError`、
且 `Display` 里含原文——两条一起钉住"只打印一次"。

### item 6 — 反向 `From<anyhow::Error>` 会让依赖变双向

**现象**：库改成 typed error 之后，CLI 里那些在闭包中回传错误的调用点编译不过，
最省事的做法是给 `necom::Error` 加一个 `From<anyhow::Error>`。

**根因**：那一条 `From` 会把 `anyhow` 重新拉回库的依赖表——刚删掉的依赖换个方向又回来了，
而且新变体 `Other(String)` 会让 typed error 退化成一个装了字符串的盒子。

**修法**：单向。`necom::Error: std::error::Error` 已经让调用方的 `?` 自然工作；
真正需要反向的地方（要求回调返回库错误的闭包）在 CLI 侧开一个唯一转换点
`libs::err::to_necom`。

**回归**：`crates/necom/Cargo.toml` 没有 `anyhow`；`libs/err.rs` 是唯一出现反向转换的文件。

### item 7 — 写 `String` 不可能失败，formatter 不该返回 `Result`

**现象**：`format_flat_clusters` 这类函数返回 `Result<String>`，唯一的失败点是
`write!(&mut String, ...)`，而这个操作在 Rust 里永远成功。

**根因**：为了统一风格而保留 `Result`，结果是每个调用点都要写一个没有意义的 `?`，
调用方还得处理一个不可能发生的分支。

**修法**：改成返回 `String`，内部用 `push_str` / `push`。调用点去掉 `?`——注意
`?` 不能作用于 `String`，去掉 `Result` 时如果漏删 `?`，报的是 `expected one of ...` 这种
和真因无关的语法错。

**回归**：`CHANGELOG.md` 的 Changed 有一条；四个 formatter 的调用点全在
`crates/necom-cli/src/cmd_necom/{clust,cut}/`。

### item 8 — 尺寸算术会静默回绕，且比 panic 更危险

**现象**：`CondensedMatrix::new(size)` 用 `size * (size - 1) / 2`。`size` 超过 `2^32` 时
debug 直接 panic，release **不回绕成 panic，而是回绕成一个小整数**，于是
`vec![0.0; len]` 分配成功，构造出一个 `size` 声称几十亿格、`data` 只有几百字节的矩阵；
之后第一次 `get` 越界。

**根因**：debug 的溢出检查让这个 bug 只在 release 出现，而 release 才是发出去的那个。

**修法**：共享一个 `condensed_len(size) -> Option<usize>`，内部 `checked_mul`，
`size == 0` 特判。能返回错误的地方翻成 `Error::InvalidParameter`；不能返回错误的
（`new` 的签名是 `-> Self`）就带消息 panic，并在 rustdoc 里写 `# Panics` 说明为什么。

**回归**：`pairmat::tests::test_condensed_cell_count_is_checked` 与
`test_condensed_matrix_new_panics_instead_of_wrapping`。`AGENTS.md` 里这条规则写成了
"用 `checked_*`，范例看 `condensed_len`"。

### item 31 — `Vec::remove(i)` 越界 panic，`get(i)` 挡不住

**现象**：`format_clusters` 要把代表成员挪到首列，写的是 `names.remove(rep_idx)`。`rep_idx` 来自
公开字段 `Cluster::rep_index`，调用方事后再 `members.pop()` 一下就越界，库直接 panic——
而它本该只是输出顺序难看一点。

**根因**：`get(i)` 拿到 `Some` 只证明"这个下标能读"，`remove(i)` 要的是"这个下标能删"；
两者之间只要 `len` 变过就不等价。更常见的错误写法是
`if names.get(rep_idx).is_some() { names.remove(rep_idx) }`——`get` 的返回值被丢掉，等于没判。

**修法**：先判边界（`i < len`）再删，越界时保留原顺序——不重排也就没有"第一个成员可换"。
凡是"字段 `pub`、不变量靠调用方维持"的结构体，输出函数一律按不可信输入写。

**回归**：`cut/partition.rs` 的越界用例：`rep_index` 指到 `members.len()` 之后，断言不 panic 且顺序不变。

### item 32 — 反查 condensed 索引：浮点开方加截断，在上限附近算错行

**现象**：`ScoringMatrix` 的键是"上三角 + 对角"的线性索引，要把某个键还原成 `(i, j)`。
第一版写成 `((-1.0 + (8 * k + 1) as f64).sqrt() / 2.0) as usize`，小矩阵全对。

**根因**：两处都不可靠。`8 * k + 1` 在 `usize` 里接近上限时先回绕；`f64::sqrt` 的舍入会把结果推到
整数边界的另一侧，`as usize` 静默截断到隔壁行。与 item 8 的 `condensed_len` 是同一族问题，
方向相反（一个是正算长度，一个是反解下标）。

**修法**：`u128` 承载 `8k + 1`，用整数 `isqrt()` 开方，再整除还原 `i`。

**回归**：单测覆盖 `k = 0`、每行首末格、`size(size + 1) / 2 - 1`。

### item 33 — 换错误变体 = 换用户可见文案

**现象**：把 `ensure_aligned` 的错误从 `InvalidParameter` 换成 `InputMismatch`，理由只是"两处对齐
检查该用同一个变体"。代码 diff 一行，CLI 的 stderr 却少了 `invalid parameter: ` 前缀——
两个变体的 `Display` 模板不同，而 CLI 打印的就是 `Display`。

**根因**：变体不只是分类，它同时决定 `Display` 的前缀与字段顺序。测试普遍断言
`contains("...")` 只查句子中段，于是"变体对齐"在测试里看起来全绿。

**修法**：换变体前打开 `error.rs` 看两个分支的 `Display`，把"用户看到的整行会变"当成行为变更
登记（CHANGELOG、`# Errors`）；只查中段的断言补一条整行断言，否则下次换变体照样无声。

**回归**：CLI 侧断言 stderr 的用例读一遍"够不够整行"；库侧 doc 里写变体名的地方同步改。

### item 37 — 有限输入平方后溢出：`inf - inf` 被 `.max(0.0)` 吞成 0

**现象**：`clust hier --method ward` 喂一张带 `1e30` 哨兵的矩阵，退出码 0、输出
`(C,(A:0.5,B:0.5));`——根边整根消失。换成 Centroid / Median，或把多格填成 `1e20`，报
`Error: node 0 already has parent 4`。三种欧氏方法三种错法，全都"看起来跑通了"；而同一张
1e20 矩阵在库层 `linkage()` 返回的三个 step 断言全过，端到端才炸。

**根因**：入口只查"输入是否有限"（`linkage_core` 的 `ensure_finite`），Ward / Centroid / Median
随后把整个矩阵平方（nn-chain 与 primitive 两条路各做一次）。有限不等于平方后有限：
`1e20² = 1e40 > f32::MAX`。之后 `lance_williams` 里 `inf - inf = NaN`，被 `d_new.max(0.0)`
吞成 `0.0`——`.max(0.0)` 本身是对的（浮点误差会产出 `-1e-7`），错在它同时吞掉 NaN。合并距离
变成 0 又破坏 `sort_and_relabel` 的前提（可约方法的合并距离单调），重排后某步引用尚未创建的
cluster id；`to_tree` 只查 `>= 2n`，四 taxa 时 `6 < 8` 照过，落到默认 `NodeId(0)`——叶子 A 被
挂两次。**错误文案与真实原因毫无关系**，这是它比"算错数"更难查的地方。

**修法**：校验留在入口、按方法给上限（Ward `sqrt(MAX/2n)`、Centroid `sqrt(2·MAX)/n`、
Median `sqrt(MAX/2)`；Median 不需要带 `n`，它的更新式没有簇大小乘积，归到 Centroid 那档会
无谓拒绝合法输入）。比较必须写 `value.abs() > limit`——平方取绝对值，只比 `>` 会让负值整类
绕过。然后在 `let d_new` 与 `.max(0.0)` **之间**各加一个 `debug_assert!(d_new.is_finite())`，
加在 `lance_williams` 的返回值上无效，那时 NaN 已经被吞掉了。primitive 路径把 `u`/`v` 改成
`Option<usize>`（nn-chain 早就这么写），否则 `min_dist` 初始化为 `INFINITY` 而 `inf < inf`
永不成立，合并步退化成"0 与 0 合并"。

边界要写清：这只保证"已填的格子不溢出"。`CondensedMatrix` 把未设置的格子读回 `0.0`，"漏设"
与"距离 0"在数据上不可区分，那种输入仍会安静地按 0 合并——所以 CLI 侧必须靠 `--missing`
把缺格显式填成有限值，而不是指望入口校验发现它。

**回归**：三条按方法参数化的"超限即报错"（断言文案含方法、cell、值与上限），一条"阈值以内
（1e9）仍能 `linkage` → `to_tree` 且边长有限"；两条"不自合并"的防御测试改成直调私有
`linkage_nn_chain` / `linkage_primitive`，因为入口会先把那类输入拒掉（见 item 40）。

## C. 发布与打包

### item 9 — `cargo publish --dry-run` 会复用 registry 里的旧副本

**现象**：删掉 `anyhow` 之后，`cargo publish --workspace --dry-run` 报几百个
`unresolved import anyhow`，而本地 `cargo build` 全绿。

**根因**：`dry-run` 走的是"打包 → 解到 `~/.cargo/registry/src/<hash>/necom-<version>` →
在那里编译"的路径。**版本号没变就不会重新解包**，于是它编译的是上一次留下的旧副本，
里面还有 `anyhow`。

**修法**：删掉那个解包目录再跑。判断自己是否踩到这一条：报错文件路径里带着
`registry/src/-<hash>/`，且错误内容和当前源码对不上。

**回归**：没有自动回归——这是 cargo 的缓存行为。记在这里，下次 dry-run 报出与源码无关的
错误时先怀疑它。

### item 10 — `cargo package --list` 永远成功，不是判据

**现象**：把 `cargo package --list` 写进发版自检，看起来在检查打包，实际什么都没检查。

**根因**：`--list` 只列文件名，不重新打包、不重新编译，`include` 漏了 README、
`license-file` 指向已移动的路径，它都照样成功。

**修法**：判据是 `cargo package`（不带 `--list`）本身通过——它会把打包后的源码在临时目录
里重新编译一遍。`build.yml` 的 `package` job 就是这条。

**回归**：`notes/RELEASING.md` 的自检清单与 `.github/workflows/build.yml` 都按这条写。

### item 11 — yanked 只警告不失败，"无关漂移"可能是修复

**现象**：`Cargo.lock` 里 `pin-project-lite` 从 0.2.18 跳到 0.2.19，看起来和本次改动无关，
被当成噪音改了回去。之后 `cargo package` 打印
`package 'pin-project-lite v0.2.18' in Cargo.lock is yanked in registry`——但构建照样过，
很容易被当成警告忽略。

**根因**：0.2.18 被 yank 了，那个"漂移"正是修复。yank 在 `cargo package` 里只警告，
在 `cargo audit` 里才失败。而这条依赖链藏在 dev 依赖深处
（`criterion → plotters → web-sys → js-sys → futures-util`），**只有 `cargo tree --target all`
看得到**，默认 target 里根本不出现。

**修法**：lock 里第三方版本莫名变动时，先 `cargo tree --target all -i <crate>` 查是不是
yank 驱动的；确认是修复就保留，别"还原无关差异"。

**回归**：`notes/dependencies.md` 的「yank 比 advisory 更早咬人」一节；发版自检里的
`cargo audit` 默认就查 yanked。

### item 12 — `cargo audit` 拉不动库时，换 git 命令行来拉

**现象**：`cargo audit` 卡住直到超时，或报 git transport 握手失败；同一时刻 crates.io 的
sparse 索引完全正常，`git ls-remote https://github.com/RustSec/advisory-db` 也正常。

**根因**：cargo-audit 用 libgit2 拉 advisory-db，在这类网络/代理下会失败，而 git 命令行
（走系统 git 的 HTTPS 栈）能过。失败后 `~/.cargo/advisory-db` 留下一个只有 `.git`、
`git status` 报 `No commits yet` 的半截 clone。

**修法**：用 git 把那个目录补全，然后 `--no-fetch` 让它用本地库：

```bash
git -C ~/.cargo/advisory-db fetch --depth 1 origin main
git -C ~/.cargo/advisory-db checkout -f -B main FETCH_HEAD
cargo audit --no-fetch
```

**回归**：`notes/dependencies.md` 的「安全审计」一节。另外记住：**无漏洞时 cargo-audit 只打印
两行、不打印 "Success"，判据是 `exit=0`**——别以为它没跑。

## D. Windows 与沙箱

### item 13 — 沙箱里 `%TEMP%` 不可写，测试会成批假失败 `[本项目 + dkrev 印证]`

**现象**：`cargo test` 一下子红了成批用例，全是 `tempfile::TempDir::new()` 的
`PermissionDenied`。看起来像代码被改坏了。

**根因**：沙箱 / 受控目录 ACL 让测试进程写不了 `%TEMP%`。不是代码问题——CI 的 Ubuntu
不受影响，所以远端永远复现不出来。

**修法**：把临时目录指到工程内，并且**必须是 Windows 路径形式**：

```bash
mkdir -p target/tmp
TMP="$(cygpath -w target/tmp)" TEMP="$(cygpath -w target/tmp)" cargo test --workspace --locked
```

**回归**：`AGENTS.md` 的「构建与测试」有这条，含"别去改测试"的提醒。dkrev 的 item 38 是同一个
坑，采取的方案是"测试写仓库内的 `state/`，文件名带 pid + 原子计数"——本仓库用的是环境变量，
效果一样，不必改测试。

### item 14 — Git Bash 的 `$PWD` 不是 Windows 路径

**现象**：`TMP=$PWD/target/tmp cargo test` 看起来设了，实际测试照样 `PermissionDenied`。

**根因**：Git Bash 里 `$PWD` 展开成 `/c/Users/...`，Windows 程序不认这个路径，通常静默回落到
`%LOCALAPPDATA%\Temp`，于是又回到了不可写的目录。失败不报"路径无效"而报"权限不足"。

**修法**：`cygpath -w` 转成 `C:\...`。任何要传给 Windows 程序的路径都走它，
别手拼斜杠。

**回归**：`AGENTS.md` 的「构建与测试」，命令是可直接复制的。

### item 15 — `error deleting lock file ... os error 5` 多半是噪音 `[本项目 + helixplay 印证]`

**现象**：`cargo build` / `clippy` / `package` 的输出里反复出现
`error deleting lock file for incremental compilation session directory ... 拒绝访问 (os error 5)`。
"error" 开头，看着像坏了。

**根因**：rustc 收尾时 unlink 一个已经消失的 session 锁，Windows 返回 `ACCESS_DENIED`
而不是 `NOT_FOUND`（杀软或文件句柄）。helixplay 里实测过：warning 指名的 `.lock` 在磁盘上
根本不存在，删掉全部残留锁之后照样出现一条。

**修法**：**不看文字看耗时**。warning + 构建 1 秒 = 忽略；warning + 卡住 / CPU 不涨 = 真坏了，
那时才按顺序清理：停后台任务 → 杀掉残留 `cargo` / `rustc` → 删 `target/*/incremental` →
用 `CARGO_INCREMENTAL=0` 编一次。只删缓存不杀进程，下一个 build 会卡在同一把锁上。

**回归**：本仓库的 `clippy -- -D warnings` 输出里一直有这条，不构成失败。
另记一条 helixplay 的结论：**删过一次 incremental 之后就不能再拿之前的耗时当基准**。

**印证**：本仓库真卡死过一次——`rustc` 的 CPU 停在 0.3 秒、四十分钟没动，
`target/debug/incremental` 涨到 3.6 GB。按上面四步重跑，35 个测试目标全过。
教训是**别把"卡住"当"慢"**：同一段命令此前 23 秒跑完，变成十几分钟就该去看进程 CPU，
而不是继续等。

### item 25 — 换行归一：库里早就对了，脏的是工作区 `[本项目]`

**现象**：每次 `git add` 都刷一屏 `CRLF will be replaced by LF the next time Git touches it`。
`git ls-files --eol` 显示当次 76 个 `i/lf w/crlf`、1 个 `i/lf w/mixed`，其余 232 个是
干净的 `i/lf w/lf`。

**根因**：这是两件事，容易混成一件。
**库内**其实早就对了——`* text=auto` + `* eol=lf` 的 clean filter 一直在工作，那 76 个
`i/lf` 就是证据，所以 `git add --renormalize .` 无事可做。脏的是**工作区副本**：
本地工具回写文件时按 Windows 习惯写了 CRLF，而 `core.autocrlf=true`（来自 PortableGit 的
系统级 `etc/gitconfig`，不是本仓库设的）在 checkout 侧又倾向 CRLF，与仓库的 `eol=lf` 打架。
没被工具碰过的 232 个文件因此是 LF，碰过的全是 CRLF。

**修法**：
- `git config --local core.autocrlf false`。只覆盖本仓库——全局那条是 IDE 自带 Git 的默认值，
  改了会影响这台机器上所有项目。
- 别指望 `git checkout-index -a -f` 重写工作区：跑完 `--eol` 一个字节都不变，
  stat 优化把"内容等价"的文件整体跳过了。
- 逐文件转：读二进制，含 `\x00` 的跳过（`notes/reference/` 下的 PDF），其余 `\r\n` → `\n`。
  当次重写 77 个，最终 309 个 `i/lf w/lf` + 1 个无换行文件 + 1 个二进制。

**回归**：`git ls-files --eol | awk '{print $1,$2}' | sort | uniq -c` 应只剩 `i/lf w/lf`；
出现 `w/crlf` 就是又被本地工具写回去了。
转完 `git status` 会报一长串 M，这是 **stat 缓存假信号**，不是内容差异——`git diff` 为空
而 `git status` 说改了，判据是 `git add -A && git diff --cached` 为空，为空即证明只动了换行。

## E. 文档与仓库

### item 16 — 生成物与源文件会悄悄漂移

**现象**：`docs/README.md` 由 `scripts/build-docs.sh` 从根 README 用 `sed` 生成。根 README 里
`CHANGELOG.md` 是相对链接，书里没有这个文件，所以此前每次都是"生成完再手工改成绝对 URL"。
下一次构建又静默回退，反复多次，diff 里总有一处莫名其妙的改动。

**根因**：生成脚本只做一部分变换，剩下的一部分靠人肉补。人肉那一步没有留痕，
于是"生成结果"和"已提交结果"永远对不上，而脚本看起来是幂等的。

**修法**：把差异推到源文件——根 README 的链接直接写成绝对 GitHub URL（在 GitHub 上照样能点）。
改完重新生成，`git diff` 为空，才算修好。

**回归**：改根 README 的任何链接之后，跑一遍 `scripts/build-docs.sh` 并确认
`git status` 里 `docs/README.md` 没有意外改动。

### item 17 — 删掉文件后，别人拿它当例子的句子会变成空话

**现象**：`notes/TODO.md` 删除之后，`AGENTS.md` 里还有两处拿它举例
（"一次性草稿不进 git（例：`notes/TODO.md`）"）。

**根因**：例子是为了让规则具体，但例子本身会消失。删除时只搜了文件内容引用，
没搜"文件名作为举例"的引用。

**修法**：删文件时按文件名全文搜一遍（`grep -rn "<basename>" --include=*.md .`），
把举例改成不带具体文件名的表述。

**回归**：没有自动检查。删任何被文档引用的文件时手动做这一步。

### item 18 — rustdoc 的短路径链接在模块文档里会解析失败

**现象**：`phylo::parser` 的模块文档里写 `[`parse_newick`]`，`cargo doc -D warnings` 报
`no item named parse_newick in scope`——尽管该函数就在同一个模块里、页面也生成了。
同一个提交里，`phylo::cmp` 的 `[`TreeComparison`]`、`phylo::taxonomy` 的
`[`read_taxonomy`]` 都能正常解析。

**根因**：未查明。三个文件的模块文档结构相同，差别只在函数定义与文档块的距离。

**修法**：改用全路径 `[`parse_newick`](crate::phylo::parser::parse_newick)`。已验证不会触发
`redundant_explicit_links`（因为短路径确实解析不了，不构成冗余）。

**回归**：`RUSTDOCFLAGS="-D warnings" cargo doc -p necom --no-deps` 在发版自检里；新写模块
文档时如果报"no item named X in scope"，先试全路径，不要在文件里到处加 `#[allow]`。

### item 19 — 文档里"已经配好了"的陈述，写的时候跑一遍 `[借自 helixplay]`

**现象**：文档写"`ref/` 已在 `.gitignore` 里"，而 `.gitignore` 里从来没有这一条。照着做的人
先被 `git status` 里冒出来的一排文件提醒一次，然后开始怀疑自己记错。

**根因**：写的时候是"打算这么配"，落笔成了"已经配好"。两者差一次验证。

**修法**：凡是"某处已经配置好 / 已经支持 / 已经有测试"的陈述，写的时候顺手跑一遍：
`git check-ignore -v <path>`、`grep -x '/ref' .gitignore`、`cargo test -- <name>`。
写"以后放这里"可以，别写成"已经在那里"。

**回归**：本仓库刚踩过一次同类——`AGENTS.md` 里"`phylo::tree`、`cmp`、`parser`、`taxonomy`
还没补模块示例"这句话在示例补齐后过时了，同一段还在"模块级示例是门槛"这条规则下面。
改规则时顺手检查同段的事实陈述。

**出处**：helixplay `docs/LESSONS.md` §15。

### item 34 — 同一个"缺失"有两种拼写，走两条完全不同的路径

**现象**：pair-scores 输入里 `NA` 与 `NaN` 看着都是"缺失"。`NA` 是 `parse::<f32>()` 失败 →
当畸形行跳过 + 警告 → 回落到 `--missing` 的默认值；`NaN` 是合法的 `f32`，直接进矩阵，
只在校验时才被拒。文档里一句"非有限值回读会报错"把两条路写成了一条。

**根因**：两者在词法层就分道了——一个解析失败，一个解析成功但值非有限。宽容与拒绝的分界线
不在"看起来像缺失"，而在 `parse` 是否成功。

**修法**：写格式文档时分两句写：`NA` 是有损的宽容路径（跳过 + 默认值兜底），
`NaN` / `Inf` 是错误。改其中一条时别顺手把另一条也改掉。

**回归**：`test_write_pair_scores_na_token_is_documented_as_lossy` 锁着 `NA` 的宽容语义；
`docs/formats.md` 的 Malformed rows 段两条路径各一句。另注：`mat to-pair` 现在仍用
`NonFiniteToken::Na` 写出，那只为让文件对下游工具可解析——CLI 的输入已在读入侧被拒，
这条分支当前走不到，别把它当成"NA 还能产生"的证据。

## F. 结构与依赖

### item 22 — 什么时候才配开一个新 crate `[借自 helixplay]`

**现象**：想把"工具"分出去，理由是"别链接那个重框架"，于是多了一个 manifest。

**根因**：分家的真实判据不是"看起来是另一件事"，而是"它有没有独立的验证面"。

**修法**：**能靠 example / feature 解决的别开 crate，有独立断言面的才配一个 manifest。**
本仓库的 `necom` / `necom-cli` 分家符合这条：库有 doctest、单元测试、`api_assertions` 三套
独立断言面，CLI 有集成测试；而且 CLI 依赖 `clap`、库不能有它。
反过来也别把工具塞进 `necom-cli` 当第二个 bin——`clap` 会跟着进库的依赖图。

**回归**：`AGENTS.md` 的模块清单写了谁依赖谁；`cargo tree -p necom` 里不应出现 CLI 的依赖。

**出处**：helixplay `docs/LESSONS.md` §12。

## G. 分层与契约

### item 26 — 注释说"库已经校验了"，先去看库代码 `[本项目]`

**现象**：`cmd_necom/cut/mod.rs` 的 `resolve_method` 注释写"阈值由 `cut::validate_method`
校验"，而 `dynamic`/`hybrid` 的 `min-size`、`max-tree-height`、`max-pam-dist` 根本不在
`validate_method` 的覆盖范围（它只认 `Method` 的 12 个变体）；另一处注释说"k 超叶数只有
`cut simple` 会警告"，实际 scan 路径走同一函数也会打。

**根因**：注释描述的是写它时的"设计意图"，不是调用链上的事实。

**修法**：写"这里已经校验/这里不会报错"之前，把被调函数的分支列一遍；列不出来就不写这句话。
校验下沉到库之后，注释改为指向具体入口（`DynamicTreeOptions::validate` / `HybridOptions::validate`）。

**回归**：改校验时 grep `already validated` / `validated by`，逐条对照被调函数。

### item 27 — CLI 兜底的校验，是库契约缺口的位置标记 `[本项目]`

**现象**：`--same` / `--missing` 的有限性在 4 个命令里查、3 个命令里不查；`KMedoids` 的
退化参数全靠 CLI 挡；`eval` 的覆盖/对齐只在 CLI 里做。外部用户直接调库时，这些约束全都不存在。

**根因**：库的构造函数不返回 `Result`、选项结构体没有 `validate`，CLI 只能就地兜底；
兜底代码一旦复制，就会漏（见上面 4 有 3 无）。

**修法**：把不变量收回库里——构造器返回 `Result`、`XOptions::validate()`、`ensure_*` 公开
辅助、解析器里补 `Error::Io { path }`。CLI 只留 flag 文案与批量上下文，不再重复判据。

**回归**：新增 CLI 校验前先 grep 库里的同名字段；库里已有 `validate` 的，CLI 不许再算一遍
（已写进 `AGENTS.md` 的分层原则）。

### item 28 — 先写表头再逐行算，失败就留半截文件 `[本项目]`

**现象**：`eval run_batch` 先写表头再逐组评估，`cut scan-simple` 先 `File::create` 再校验
范围；坏输入留下一个只有表头（或全空）的 outfile，下游脚本把它当正常结果读。

**根因**：输出与计算交错，错误发生在已经落笔之后。

**修法**：先把结果算进内存，全部成功后再开 writer（`run_batch` 现在的做法）；必须流式时，
把"第一条成功的结果"当作打开表头的条件（`run_scan` 的 `header_written`）。

**回归**：错误路径断言"outfile 未被创建 / 内容保持原样"，不是只断言退出码。

### item 29 — 批量模式的错误不带上组名，等于没报 `[本项目]`

**现象**：`eval partition` 批量对齐失败只报 `partition sample sets do not match: ...
first/second partition`，用户不知道是哪个 group；修之前 CLI 自己的版本是带组名的。

**根因**：校验辅助不知道分组，CLI 把它换成库调用时没有补 `context`。

**修法**：`Error::context(format!("group {group}"))`；库侧文案只描述"两个分区"，分组信息由
调用方补，这样 CLI 与库两边的措辞都不必退让。

**回归**：批量路径的错误断言带 `group ` 前缀。

### item 30 — 扫描区间的上限要数展开后的阈值，不是步数 `[本项目]`

**现象**：`ScanRange` 以 `n_steps < MAX_SCAN_STEPS` 判上限，但 `values()` 会额外产出 `end`
（最多 `n_steps + 2` 个值）；`end` 只比最后一个网格点大不到 `1e-9` 时，旧实现干脆不补 end。

**根因**：上限判断与展开算法分头写，两处口径不一致。

**修法**：把"是否追加 end"抽成一个函数，cap 按 `n_steps + 1 + appends_end` 判；末点用相对
epsilon（`step` 的倍数）判断，宁可把最后一点替换成 `end`，也不要同时出现"最后一点 + end"。

**回归**：`range_rejects_more_than_the_cap`、`end_is_kept_when_the_remainder_is_below_the_epsilon`、
`last_grid_point_snaps_to_end_instead_of_duplicating_it`。

### item 35 — clap 的 `default_value` 让 `contains_id` 恒真

**现象**：`pl condense` 要让 `--map-out <path>` 隐含 `--map`。判断写成
`args.contains_id("map_out")` 之后，没给 `--map-out` 的调用也被当成"给了"——默认路径永远被覆盖。

**根因**：`contains_id` 问的是"matcher 里有没有这个 id"，不是"用户写没写"。`default_value`
在解析阶段就把值填进 matcher，两件事从此分不开。

**修法**：需要区分"用户是否显式给出"的参数不设 `default_value`；默认值在执行里用
`get_one(..).map(..).unwrap_or(默认)` 兜，`contains_id` 才恢复原意。

**回归**：`cli_pl_condense.rs` 里"只给 `--map` 时仍写 CWD 的 `condensed.tsv`"那条用例——
`contains_id` 恒真时它是唯一会红的。

### item 36 — 读入入口变严格后，下游"空输入算成功"的分支成了死代码

**现象**：`libs::io::read_trees` 从宽容改成"空输入报错"（对齐库的 `from_reader`）之后，
`nwk label` / `nwk subtree` 里还留着 `if trees.is_empty() { return Ok(()) }`。

**根因**：宽容分支写的时候是入口契约的一部分。入口换了契约，调用点不会编译报错，
只会变成永不执行——而它还在对外宣称"空输入算成功"，下一个人照着它写就与库的行为矛盾。

**修法**：改入口语义时 grep 所有 `is_empty()` / `len() == 0` 的早退分支，逐条问"入口还允许这种
输入吗"，不允许就删。命名一起理：入口名里的修饰词要标出**放宽了什么**
（`read_trees_allow_empty`），严格版用无修饰的名字；反过来（名字叫 `read_all_trees` 却是严格的）
会诱导误用。

**回归**：空文件用例断言非 0 退出——锁的是入口行为，不是分支；`io.rs` 的 doc 首行写明每个入口
对空输入的处置。

### item 38 — 多输入命令的 `stdin` 守卫，只修一个命令族会漏

**现象**：`ensure_single_stdin` 只被 `eval` 的三个命令调用。其余 11 个命令的 12 组双输入都能
同时写 `stdin`，其中 8 组 exit 0 且输出是"空的"或"没动过的"：`nwk prune stdin -l stdin` 原样
输出、`nwk order stdin -l stdin` 不重排、`nwk distance stdin -l stdin` 一行不打、
`mat from-vector` 吐 0 字节。用户会以为本来就没东西可做，不会想到是少读了一个输入。

**根因**：`libs::io::reader` 对 `"stdin"` 每次都返回同一个 `io::stdin()`，谁先读谁读走；
第二个读取者看到什么取决于第一个读到哪（`nwk replace` 先读映射表，`nwk order` 先读树），
所以不存在"总是 EOF"这种通用机理。更要紧的是判据本身跨参数，而加载器一次只看到一个路径——
把它塞进 `read_names` 之类的地方天然装不下，只给"当时有多个输入的那一族"加，就漏了其余。

**修法**：守卫留在命令入口，在打开任何输入之前调一次，参数是这条命令所有可能来自路径的输入
（含 `-l`、`--olo`、位置参数）。判据与 `reader` 共用同一条精确比较，不要 `eq_ignore_ascii_case`
——`reader` 不认大写，会去开一个叫 `STDIN` 的文件，判成"两个 stdin"反而拒了合法调用。

**回归**：参数化 CLI 测试表逐行覆盖（15 组 / 14 条命令），断言退出非零且 stderr 含同一句话。
表里要写全必填参数，否则会先在 clap 的用法错误（exit 2）上失败，而不是断言的那句话。
新增多输入命令时，先数一遍"这条命令能同时读几个 `stdin`"。

### item 39 — 同一个"重复名的唯一匹配"，两条路径给了相反答案

**现象**：`((A:1,A:2):1,B:3);` 上 `nwk rename --node A --rename X` 改的是第二个 A，
`nwk replace` 改的是第一个。两条命令各打一句 `using one match` / `replacing only the first
match` 的警告，用户无法预知命中哪个。

**根因**：`stat::name_id()` 是 `BTreeMap` 的 `.collect()`，重名后者胜；`node_by_name()` 顺序扫描
取第一个。冻结的设计笔记写的是"以第一次出现为准"，所以这不是"两套口径并存"，是实现漂移——
文档早已定了，代码没跟上，测试也没锁。

**修法**：`name_id()` 改 `entry().or_insert(id)`（首胜），与 `node_by_name` 和设计笔记对齐；
只在重名输入上改变行为。凡"按名建一次索引"的新代码一律复用 `name_id`，别就地再写一个
`.collect()` 或全表扫描——`replace_annotations` 当初每条映射键都调一次 `node_by_name`，
既是 O(n·m)，也正好绕开了这条判据。

**回归**：CLI 测试同跑 `rename --node` 与 `replace`，断言命中同一个（第一个）节点；
`design/phylo.md` 那句"以第一次出现为准"就是契约，改 `name_id` 前先读它。
