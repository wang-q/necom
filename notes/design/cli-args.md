# CLI 参数命名规范

> 状态：**已冻结**（2026-12-04 定版）。给命令加选项、改选项名、或动 `libs/args.rs` 之前读这一篇。
>
> 与 `denied.md` 的关系：那里面记的是「不做什么」（不留隐藏别名、不做全局一字母一义），
> 这里记的是「做什么、为什么」。两边讲的是同一套决定，改动时一起改。

## 0. 规则放在哪一层

命名规则有四个落点，各写各的，不互相复述：

| 层 | 位置 | 读者 | 只写 |
| --- | --- | --- | --- |
| 硬约束 | `AGENTS.md`「参数命名 (Option Naming)」 | 改代码的人 / agent | 必须遵守的条目与检查清单 |
| 规则与理由 | 本篇 | 维护者 | 为什么这么定、被否的方案、修订史 |
| 用户可见事实 | `docs/cli.md` | 使用者 | 字母归属表、`no-` 规则、旧 → 新迁移 |

`--help` 只写单个选项做什么，不解释命名规则。规则变了，改上面三处，不是 39 份 help。

改造期间还有一份逐项审计稿（问题清单 + 实测命令）。按 `AGENTS.md` 的草稿政策它不入库，结论
已经并进本篇与 `denied.md` 后删掉了：以后再发现参数问题，直接在本篇对应规则下加条目，不要
另开一份审核稿。

## 1. 七条规则

### R1 一个概念一个名字

同一个词不在两个命令里指不同的东西；同一个概念不在两个命令里换名字。

* 扁平布局是 `--format`，方阵布局是 `--matrix-format`，分区文件读取是 `--partition-format`。
  三者都叫「格式」，但域不同，混用时 clap 只会报「值不合法」，离原因很远。
* 选算法 / 选口径一律 `--method`：`clust hier`、`mat {compare,from-vector,transform}`、
  `nwk {distance,replace}` 共用。历史上的 `--mode` / `--op` 已并入，没有别名。
* 判据：把 flag 名单独写出来，不写命令名，能否说清它选什么。

### R2 长名与行为同向

否定的、删除的、关闭的语义写进名字，不指望 help 第一句话补救。

* `--no-internal` / `--no-leaf` 是排除开关。`--internal` 读作「包含内部节点」，而它做的是
  相反的事——`nwk label --internal` 打出的是叶子。
* `nwk topo` 的 `--comment` 是「保留注释」，同名的 `nwk comment` 是「加注释」；后者已改名
  `--comment-text`，前者靠 `-K` + help 里的 "keep" 区分，是本规则唯一的遗留折中。
* 已修掉的反例：`nwk to-tex --style`（其实是关样式，已删）、`nwk distance --mode phylip`
  （其实是输出矩阵，已拆成 `--phylip`）。

### R3 短标志的单位是一级子命令

`nwk`、`mat`、`clust`、`cut`、`eval` 各算一个单位。族内一个字母一个含义；跨族可以复用，
因为两族永不出现在同一条命令行里。

* 二级命令不是单位：`nwk label` 与 `nwk topo` 共用 `-I` 是**必须**的，不是巧合。
* 「全局一字母一义」被否过：它删掉了 8 个本来不冲突的绑定，代价没有对应的收益。

### R4 每个选项都要有短标志

族内冲突的解法是重新分配字母，不是把选项留成长名。

* 分配顺序：词首小写 → 词首大写 → 空闲字母。`nwk` 就是这样把四个 `-s`、四个 `-c` 摊开的。
* `no-` 前缀不算词首：`--no-internal` / `--no-leaf` 取 `I` / `L`，来自后面的名词，也因此
  不必和 `--node` 抢 `-n`。
* 「用 shell 补全解决长名」被明确否掉：补全只在少数交互式 shell 里成立，脚本、CI、文档
  示例里都得手打。
* 唯一例外 `nwk stat --style`：两个取值 + 默认值，`--style line` 比多数带字母的布尔还短，
  字母让给了更常打的 `--string`。**新增例外要先改这一条。**

### R5 `-l` 全族保留给 `--name-list`

`--lca` / `--lax` 不加短标志。名字列表误当 LCA 用时，旧实现会把 `A,B` 当路径打开
（`cannot open A,B`），比报「未知参数」难查得多。这条是 R3 的推论，单独写是因为它是唯一
一条不为「打字省事」而留的字母。

### R6 不留隐藏别名

改名就是断。旧拼写由 clap 报 `unexpected argument`，迁移成本由 `CHANGELOG.md` 的
Unreleased「旧 → 新」表承担，必要时 clap 自己会提示 `a similar argument exists: '--no-internal'`。

* 反向或异义的别名一律删：`nwk to-tex --style`、`nwk comment --comment`。
* 同义短拼写可以留，目前只有 `nwk label --extra-column` 的 `--column`：它没有第二个含义，
  也不会让人把两个概念混起来。新增别名按「默认不批」处理。

### R7 规则要有测试守

* `short_flags_are_unique_within_each_command_family`（`crates/necom-cli/src/necom.rs`）
  递归遍历 `build_cli()`，按一级子命令分组收集 `short → {long}`，组内多义即失败。
  它唯一抓不到的是「某个选项压根没字母」，所以 R4 的另一半靠人看。
* 长名没有结构测试：程序判不出「名字是否说谎」。守它的是 help 首词、`docs/cli.md` 的对照表、
  以及 code review。
* 改名时加行为断言：旧名被拒（`command_old_exclusion_flag_names_are_rejected`）、新名与
  短标志输出逐字节相同（`command_exclusion_flags_are_named_no_something`）。

### R8 无效组合：能继续就 warn，写不出东西就 bail

名字对了，还得说清哪几个参数在一起没有意义。统一成一条：

* **继续**（warn 一次，输出仍然可用）：`--same` / `--missing` 配 PHYLIP 输入、
  `--method` 配 `--phylip`、`--root` 配别的选择器、`--deladderize` 配 `--name-list`。
  判据是「用户拿到的结果照样能读」，代价只是几个参数白给。
* **失败**（bail，且不创建、不截断输出文件）：结果会非法或为空的时候——
  `nwk distance --phylip` 的选择集为空、`--min-size 0`、分区为空、MATRIX 与 `--other` 同给。
* **不自动纠正**：静默把 `--same` 用到 PHYLIP 上、或替用户猜输入格式，比直接报错更难查。
* 有默认值的选项（`--method`、`--input-format`）用 `value_source` 判断是否显式给出，
  否则每次运行都响一声，用户很快学会忽略警告。

## 2. 新增或修改选项的检查清单

1. **先查词汇表**：`docs/cli.md` 里已有同概念（`--method`、`--format`、`--rep`、`--same` …）
   就复用，不新造词。
2. **定长名**：过一遍 R1 / R2。删除类用 `no-`，选择类用正向名词。
3. **定短标志**：族内按 R4 顺序取字母，然后跑 `short_flags_are_unique_within_each_command_family`。
4. **写 help**：`args.rs` 里 `.help(...)` 一句说清默认值与单位；`help/<cat>/<cmd>.md` 的 Notes
   补一句行为边界；跨命令概念同步 `docs/cli.md` 的表。
5. **改名时**：`CHANGELOG.md` 的「旧 → 新」表加一行，`docs/cli.md` 对应表同步，全仓 grep 旧名
   （含 help 与 docs 的示例命令），加新旧等价 + 旧名被拒的测试。
6. **不加别名**（R6）。

## 3. 修订史（别再来一次）

短标志的约束单位改了四版，每次都因为上一条把成本推给了用户：

1. **全局一字母一义** —— 删掉 8 个绑定。过严：跨族本来不冲突，`nwk` 与 `mat` 不会同屏。
2. **二级命令内唯一** —— 等于没有约束，`nwk label` 与 `nwk topo` 可以各用各的 `-I` 指不同东西。
3. **族内唯一，冲突项转长名** —— 被否：手打 `--support-as-labels` 是把成本从维护者转给使用者。
4. **族内唯一 + 每个选项都有字母**（定版），分配顺序为词首小写 → 词首大写 → 空闲字母。

同一天补的 R2 来自实践：字母定稿后 `-I --internal` 仍然反着读，改名 `--no-internal` 才发现
「字母取自实词」和「长名带否定」是同一件事的两面。

## 4. 边界与既定事实

* **唯一未决**：`nwk topo --comment`（保留注释）与 `nwk comment --comment-text`（加注释）。
  旧名冲突已经拆开，但 `--comment` 这个词本身仍有「加」与「保」两种读法；再动它要连带
  `--bl` 的「保留」语感一起考虑，属下一个破坏窗口。
* `--input-format` 已经统一：`mat {compare,format,subset,transform}`、`clust {nj,upgma,hier}`、
  `cut hybrid` 都用同一个读取路径（`libs/matrix.rs` 的 `read_named_matrix`），`pair` 都是三列
  score 列表。新增读矩阵的命令直接复用，不要另写分支。
* `-` 与 `stdin` / `stdout` 等价（`libs/io.rs` 的 `is_stdin` / `is_stdout`）。新增的输入输出
  参数不要自己比较字符串，用 `is_stdin_arg` / `is_stdout_arg`，否则 `-` 会当成文件名。
* **输出树 / 图的命令只处理第一棵树**：`nwk {to-dot,to-svg,to-tex}` 遇到多树文件时画第一棵并
  warn。见过的另两个方案都不选：报错会让 `nwk to-dot *.nwk` 这类用法整体失败；每棵一个文件
  则把输出路径变成模板（`a.nwk.1.dot`），得先定义一套命名规则。新增可视化命令照此。
* **`eval partition` 的默认 `pair` 与 `clust` / `cut` 的默认 `cluster` 方向相反**，这是刻意
  留的：两边都改会动到更多脚本。代价是 `clust --format cluster` 的输出直接喂进 `eval` 会被
  按两列读取、多余成员丢掉，所以 `--partition-format pair` 在见到第三列时 warn，`docs/cli.md`
  也把两种 `pair` 的列数列成表。动默认值前先读这一段。

## 5. 写选项时沿用这些既有模式

审计里确认过、修别的问题时应当照抄的做法（写成代码约定，不是新规则）：

* **方法表是单一真源**：`cut` 的 `METHOD_FLAGS` 同时是 flag 拼写、隐藏别名、检测顺序与两套
  help 的来源；`mat compare` 的 `METHODS` 同理。新增一种方法改表，不散着加 `if`。
* **必选其一用 `ArgGroup`**：`cut simple` / `scan-simple` 的 `method` 组，让「没给方法」在
  clap 解析阶段就失败，而不是运行到一半才 bail。
* **`value_source` 区分显式值与默认值**（`lessons.md` item 35）：`--method`、`--input-format`
  是否被用户点名，靠它而不是 `contains_id`。
* **writer 在输入校验之后打开**：`mat format`（load → `check_strict_names` → writer）、
  `cut scan-simple`（先验区间再开 `--stats-out`），坏参数不会截断已有输出。
* **多输入只允许一个标准输入**：`libs/io.rs::ensure_single_stdin`，`stdin` 与 `-` 都算
  （`lessons.md` item 38 记录了漏一处的后果）。
* **互斥错误手写**：`eval partition` 一次报出四个选项与冲突数量，比 clap 的「两个参数不能一起
  用」有用；这条选择冻结在 `denied.md`。
* **不适用就报错，不静默接受**：`--no-singletons` 缺 `--other` 直接 bail；反过来，结果仍然
  可用的组合按 R8 只 warn。两者的分界线见 R8。
