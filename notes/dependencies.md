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

## 什么情况下改回去

只有仓库变成纯库——删掉 `necom-cli`、不再发二进制、也不再要求三平台可复现构建时——才值得考虑移除 lock 的跟踪。届时要在同一提交里一并删掉 CI 的 `--locked`，否则流水线立刻失败。

## 参考

* Cargo Book: <https://doc.rust-lang.org/cargo/guide/cargo-toml-vs-cargo-lock.html>
* 相关提交：`85b6034`
