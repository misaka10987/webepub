<p align="center"><img src="asset/icon.svg" alt="webepub icon" width="100" height="100"></p>

<h1 align="center">webepub</h1>

**webepub**（读作[「歪比巴卜」](https://zh.moegirl.org.cn/%E7%96%AF%E7%8B%82%E6%88%B4%E5%A4%AB#.E6.88.B4.E5.A4.AB.E8.AF.AD)，[植物大战僵尸](https://zh.wikipedia.org/wiki/%E6%A4%8D%E7%89%A9%E5%A4%A7%E6%88%98%E5%83%B5%E5%B0%B8) [疯狂戴夫](https://zh.moegirl.org.cn/%E7%96%AF%E7%8B%82%E6%88%B4%E5%A4%AB) 口音）是一个将 `.epub` 文件转为 HTTP 服务以在浏览器中阅读的命令行工具。

## 使用

安装 Rust 稳定版后，在仓库根目录运行：

```sh
cargo install --path . --locked
webepub --browser --auto-close "我的书.epub"
```

默认只监听本机随机端口，终端会输出首页地址。也可以固定地址和端口：

```sh
webepub --listen 127.0.0.1:8000 book.epub
```

- `--allow-remote` 解除默认的内容安全策略，允许书内脚本执行和加载远程资源。脚本可能读取书中内容并发送到外部，请仅为可信书籍开启。
- `--browser` 通过 `xdg-open` 打开首页。默认不开启。
- `--auto-close` 启用页面报活和自动退出。所有已知页面发出离开通知后，服务会再等 15 秒，期间收到请求会取消提前退出。浏览器缓存、冻结页面或丢失通知时，服务可能继续运行。
- `--auto-close-timeout 72h` 设置连续无请求的退出时限，也可使用 `30m` 等时长。仅在启用自动退出时生效。后台标签页的定时器可能暂停，建议保留较长时限。
- 默认持续运行，按 Ctrl+C 停止。服务没有访问认证，监听非回环地址可能让其他人读取整本书。

首页直接展示书名和作者，展开「书籍信息」或「目录」查看详情。搜索会在服务端匹配阅读顺序中的章节标题和正文，返回章节链接。搜索通过 OpenCC 统一繁简字形，例如「苏秦」也能匹配「蘇秦」，显示时保留原文。「打印本页」打开保留原书样式的无控件版本，再用浏览器打印。新增元素均带有 `data-webepub` 和类名或 ID，可用用户样式表调整。中文界面文案集中在 `src/zh.rs`。

## Linux 文件关联（可选）

确保桌面环境的 PATH 包含 webepub 所在目录（通常为 `~/.cargo/bin`）。也可以把桌面文件中 Exec 行的 webepub 改为可执行文件的绝对路径。

```sh
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
install -Dm644 packaging/webepub.desktop "$apps/webepub.desktop"
update-desktop-database "$apps"
```

如需设为默认阅读器，再运行 `xdg-mime default webepub.desktop application/epub+zip`。

## 支持范围

读取 EPUB 2 NCX 和 EPUB 3 导航文档，目录不可用时按 OPF 阅读顺序生成链接。书内文件在内存中解压，总量上限 512 MiB。文本使用 UTF-8。适合普通无 DRM 的 XHTML 书籍，不处理加密、字体混淆或固定版式分页。默认的浏览器内容安全策略限制书内脚本与远程资源，外部网页链接可以点击打开。

## 开发检查

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
desktop-file-validate packaging/webepub.desktop
```
