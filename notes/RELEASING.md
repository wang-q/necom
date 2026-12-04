# 发版

两条命令，按顺序执行。第一条故意停在上传之前，第二条是纯 Cargo 命令。

## 发布前自检

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace -- --test-threads=1
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p necom
cargo package -p necom
cargo audit
```

`cargo package --list` 只列文件、永远成功，不是判据。判据是 `cargo package`（不带 `--list`）本身通过——它会把打包后的源码重新编译一遍，`include` / `exclude` 或元数据写错会在这里失败——以及列表里没有 `ref/`、`target/`、`.screenshots/`、`.idea/`、`.trae/` 这些被 `.gitignore` 忽略的目录。

`cargo audit` 要联网拉 advisory-db。cargo-audit 自带的 libgit2 在某些网络下拉不动（`git` 命令行却可以），那就先 `git -C ~/.cargo/advisory-db fetch` 再用 `cargo audit --no-fetch`，做法见 `notes/dependencies.md` 的「安全审计」。这一项目前靠人工记得住，CI 里还没有对应 job。

## 1. 改版本号、写 CHANGELOG、打 tag

```bash
cargo release patch --execute
```

`release.toml` 里设了 `publish = false`，所以 `cargo-release` 除上传之外的事都做：

* 改 `[workspace.package]` 的 `version`，两个 crate 都继承它；
* 把 `[workspace.dependencies]` 里 `necom` 的版本要求改成新版本；
* 更新 `README.md` 的 `Current release:` 行；
* 把 `CHANGELOG.md` 的 `## Unreleased` 段改成新版本号，并在顶部开一个新的空 `Unreleased`；
* 提交、打 `v<version>` tag、推送这两者。

`v<version>` 是两个 crate 共用的唯一 tag：`release.toml` 的 `tag-name = "v{{version}}"` 覆盖了 cargo-release 的默认命名。没有这条配置时，位于 `crates/` 下的 crate 会被标成 `necom-v<version>` 与 `necom-cli-v<version>` 两个 tag。

去掉 `--execute` 就只打印 diff、不落盘：

```bash
cargo release patch
```

`patch` / `minor` / `major` 都相对于当前 workspace 版本。若这次不是规整递增，直接写明版本号：

```bash
cargo release 0.5.0 --execute
```

## 2. 上传

```bash
cargo publish --workspace
```

Cargo 1.90 起，这条命令按依赖顺序发布 workspace 里的所有 crate：先把整批打完包，再用 `target/package/tmp-registry` 下的临时本地 registry 让每个 crate 对着同伴做 verify，最后才上传。

那一步 verify 正是首发能一次过完的原因：`necom-cli` 是对着刚打包出来的 `necom` 构建的，不取决于 crates.io 索引里当下有什么。若像 `cargo-release` 那样把两个 crate 分开验证，首发必失败，因为 `necom` 还不在 crates.io 上。

先预览一遍，包含完整的 verify 构建：

```bash
cargo publish --workspace --dry-run
```

## 首次发布之前

```bash
cargo login          # 每台机器一次
```

从 CI 发布时需要设 `CARGO_REGISTRY_TOKEN`。

crates.io 对**新 crate** 的限流比已有 crate 的新版本严格得多：先允许连发 5 个，之后大约每 10 分钟 1 个。本 workspace 只发两个 crate，首发落在连发额度之内。

### 首发的一次性文案清理

`cargo release` 只改 `Current release:` 行和 CHANGELOG，下面几处要手动改，否则 crates.io 与文档站会继续写“尚未发布”：

* `README.md`：删掉 “Until the first crates.io release lands, use the `--path` form above.”，并把 Library 段的 `necom = "0.4"` 改成实际发布的版本要求。
* `docs/library.md`：删掉 “The crate is not published on crates.io yet…” 那一段，同步上面的版本要求。
* `docs/README.md` 由 `scripts/build-docs.sh` 从根 README 生成，不要手改。
* `crates/*/README.md` 用的是绝对链接，crates.io 页面可直接访问；根 README 里的相对 `docs/` 链接只影响 GitHub，不用动。

## 上传中途失败时

`cargo publish` 不是原子的。若在第二个 crate 上失败，第一个已经上传，无法撤回。

不要直接重跑整条命令。先确认哪些版本真的上去了，再只补发缺的那个：

```bash
cargo publish -p necom-cli
```

已存在的版本不能重新发布。若内容必须改，用 `cargo release patch --execute` 再升一版，发布新版本。

## 版本策略

两个 crate 共用 workspace 版本，一起发布；`necom-cli` 要求版本匹配的 `necom`，所以用户装到的二进制，就是基于它编译时所用的那个库。

CI 的 `semver` job 用 `cargo-semver-checks` 以最近一次 tag 为基线比对 `necom` 的公开 API。当前是 `continue-on-error`，因为 API 还在动；定稿后删掉那一行，它就成了阻断门禁——届时任何未写进 CHANGELOG 的破坏都会让 CI 失败。
