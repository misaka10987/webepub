mod book;
mod lifetime;
mod server;
mod view;
mod zh;

use anyhow::Result;
use clap::Parser;
use std::{net::SocketAddr, path::PathBuf, time::Duration};
use tokio::net::TcpListener;
use tracing::{info, warn};

#[derive(Parser)]
#[command(version, about = "在浏览器中阅读本地 EPUB 文件")]
struct Args {
    /// EPUB 文件路径
    file: PathBuf,
    /// 监听地址和端口，0 表示随机端口
    #[arg(long, default_value = "127.0.0.1:0")]
    listen: SocketAddr,
    /// 使用 xdg-open 打开浏览器
    #[arg(long)]
    browser: bool,
    /// 允许书内脚本和远程资源，仅用于可信书籍
    #[arg(long)]
    allow_remote: bool,
    /// 空闲超时后退出
    #[arg(long)]
    auto_close: bool,
    /// 空闲时限，例如 30m、72h
    #[arg(long,default_value="72h",value_parser=humantime::parse_duration)]
    auto_close_timeout: Duration,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let args = Args::parse();
    let book = book::Book::open(&args.file)?;
    let (app, shutdown) = server::router(
        book,
        args.allow_remote,
        args.auto_close.then_some(args.auto_close_timeout),
    )?;
    let listener = TcpListener::bind(args.listen).await?;
    let url = format!("http://{}/", listener.local_addr()?);
    info!("Serving {url}");
    println!("{url}");
    if args.browser {
        tokio::spawn(async move {
            match tokio::process::Command::new("xdg-open")
                .arg(url)
                .status()
                .await
            {
                Ok(status) if status.success() => {}
                result => warn!(?result, "xdg-open failed"),
            }
        });
    }
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await?;
    Ok(())
}
