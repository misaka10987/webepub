<p align="center"><img src="asset/icon.svg" alt="webepub icon" width="100" height="100"></p>

<h1 align="center">webepub</h1>

**webepub**（读作[「歪比巴卜」](https://zh.moegirl.org.cn/%E7%96%AF%E7%8B%82%E6%88%B4%E5%A4%AB#.E6.88.B4.E5.A4.AB.E8.AF.AD)，[植物大战僵尸](https://zh.wikipedia.org/wiki/%E6%A4%8D%E7%89%A9%E5%A4%A7%E6%88%98%E5%83%B5%E5%B0%B8) [疯狂戴夫](https://zh.moegirl.org.cn/%E7%96%AF%E7%8B%82%E6%88%B4%E5%A4%AB) 口音）是一个将 `.epub` 文件转为 HTTP 服务以在浏览器中阅读的命令行工具。

## 安装

```shell
cargo install webepub
```

## 使用

```shell
webepub --browser --auto-close "${path-to-book}.epub"
```

使用 `--help` 获取更多信息。

非原文的新增元素均带有 `data-webepub` 和类名或 ID，可用用户样式表调整。

## 支持范围

读取 EPUB 2 NCX 和 EPUB 3 导航文档，目录不可用时按 OPF 阅读顺序生成链接。书内文件在内存中解压，总量上限 512 MiB。文本使用 UTF-8。适合普通无 DRM 的 XHTML 书籍，不处理加密、字体混淆或固定版式分页。默认的浏览器内容安全策略限制书内脚本与远程资源，外部网页链接可以点击打开。

## 开发检查

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
desktop-file-validate packaging/webepub.desktop
```
