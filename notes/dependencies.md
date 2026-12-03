# 依赖与 Cargo.lock 策略

## 结论

`Cargo.lock` 提交进仓库，并且始终与 `Cargo.toml` 保持同步。

## 现状

* `Cargo.lock` 已被 Git 跟踪。
* `.gitignore` 在忽略列表处留了说明：workspace 产出二进制，所以 lock 提交。
* 提交 `85b6034 ci: commit the lock file and fix the workflow drift` 是补上 lock 的那一次。
* `build.yml` 的 test / clippy / MSRV check 与 `publish.yml` 的测试、三平台打包，全部编译命令都带 `--locked`。
* 两个 crate 都是 `publish = true`；`necom-cli` 带 `[[bin]] name = "necom"`，发布物是三平台预编译二进制。

## 为什么提交

1. **有二进制产物，且是预编译发布。** 同一个 tag 在不同时间重打必须得到同一组依赖版本，否则 release 二进制不可复现。
2. **`--locked` 才成立。** 没有 lock 文件，CI 里所有 `--locked` 都会直接失败；去掉 lock 就必须把 `--locked` 全部删掉，依赖解析退化成每次构建都可能变化。
3. **MSRV 1.89 的 job 需要钉住。** 任一依赖发布一个抬高 MSRV 的 semver-compatible 补丁版，都会让 MSRV job 无缘无故变红且难定位；有 lock 时这种破坏只会在主动升级依赖时出现。
4. **库 crate 的顾虑不适用。** Cargo 把 `necom` 当依赖时会忽略它自带的 lock；`cargo package --list -p necom` 显示 `.crate` 内仍会生成一份 `Cargo.lock`，那只用于该包自身的校验与 `cargo install --locked`，与仓库是否跟踪 lock 无关。

## 代价

* 依赖的安全更新与 bug 修复不会自动进来，lock 会逐渐陈旧。
* 改动依赖时 `Cargo.lock` 会产生冲突。不要手工编辑冲突块，用 `cargo update -p <crate>` 或整份重新生成。

## 日常维护

* 升级单个依赖：`cargo update -p <crate>`（需要时加 `--precise`），随后按三件套验证再提交。
* 约一两个月单独做一次 `cargo update` 提交，跑完三件套再提交，不要等 CI 报错才回头处理。
* 提交前验证：`cargo fmt`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --locked`。
* `cargo tree -d` 查重复版本；`cargo report future-incompatibilities` 定位 future-incompat 依赖（CI 已把依赖的 build warnings 放宽为 warn）。

## 安全审计

用 `cargo audit`（RustSec advisory-db）。它不在三件套里——要联网拉库，跑不通时不该阻断本地验证——但**发版前必须跑过一次**，位置见 `notes/RELEASING.md` 的自检清单。

```bash
cargo install cargo-audit --locked     # 每台机器一次
cargo audit
```

`cargo audit` 走 `https://github.com/RustSec/advisory-db.git`，网络在 git transport 握手阶段就断的情况遇到过（crates.io 的 sparse 索引同时正常，所以不是 cargo 配置问题）。**git 命令行能通、cargo-audit 自己的 libgit2 不行**，所以改用「git 拉库 + `--no-fetch`」：

```bash
git -C ~/.cargo/advisory-db fetch --depth 1 origin main
git -C ~/.cargo/advisory-db checkout -f -B main FETCH_HEAD
cargo audit --no-fetch          # 已有本地库时不再联网
```

`cargo audit` 第一次运行会在 `~/.cargo/advisory-db` clone 一份；如果那次 clone 中途断了，目录里只剩一个 `.git` 且 `git status` 报「No commits yet」，用上面两条 `git` 命令把它补全即可，不必删目录重来。

现状：**2026-12-03 跑通**，134 个依赖、1596 条 advisory，无漏洞；默认也检查 yanked（`--no-yanked` 才关），同样无告警。是否加 CI job（周更，或随 `Cargo.lock` 改动触发）还没定；真要加，注意它依赖 advisory-db 的可用性，失败时应当只警告不阻断。

### yank 比 advisory 更早咬人

踩过一次：`pin-project-lite 0.2.18` 被 yank，路径是 dev 依赖 `criterion → plotters → web-sys → js-sys → futures-util`，**只有 `cargo tree --target all` 才看得到**（默认 target 下不出现）。`cargo package` 会打印 `package 'pin-project-lite v0.2.18' in Cargo.lock is yanked in registry`，但构建照样过，很容易被当成噪音。

处理：`cargo update -p pin-project-lite --precise <未 yank 的版本>`，然后照常同步 `Cargo.lock`。

**教训**：`Cargo.lock` 里第三方版本号莫名其妙变动时，先查是不是 yank 驱动的修复，别当成无关漂移改回去——那正是把一个修复还原成告警的操作。

## 什么情况下改回去

只有仓库变成纯库——删掉 `necom-cli`、不再发二进制、也不再要求三平台可复现构建时——才值得考虑移除 lock 的跟踪。届时要在同一提交里一并删掉 CI 的 `--locked`，否则流水线立刻失败。

## 参考

* Cargo Book: <https://doc.rust-lang.org/cargo/guide/cargo-toml-vs-cargo-lock.html>
* 相关提交：`85b6034`
