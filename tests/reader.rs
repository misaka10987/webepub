use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    process::{Child, Command, Stdio},
    time::Duration,
};
use zip::{ZipWriter, write::SimpleFileOptions};

struct Server(Child, String);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Server {
    fn start(legacy: bool, extra: &[&str]) -> Self {
        let path = std::env::temp_dir().join(format!("{}.epub", uuid::Uuid::new_v4()));
        let mut zip = ZipWriter::new(File::create_new(&path).unwrap());
        let mut add = |name: &str, data: &str| {
            zip.start_file(
                name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
            )
            .unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        };
        add("mimetype", "application/epub+zip");
        add(
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="OPS/book.opf"/></rootfiles></container>"#,
        );
        let (version, nav) = if legacy {
            add(
                "OPS/toc.ncx",
                r#"<ncx><navMap><navPoint><navLabel><text>旧目录</text></navLabel><content src="one%201.xhtml#top"/></navPoint></navMap></ncx>"#,
            );
            (
                "2.0",
                r#"<item id="n" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#,
            )
        } else {
            add(
                "OPS/toc.xhtml",
                r#"<html xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol><li><a href="one%201.xhtml#top">新目录</a></li></ol></nav></body></html>"#,
            );
            (
                "3.0",
                r#"<item id="n" properties="nav" href="toc.xhtml" media-type="application/xhtml+xml"/>"#,
            )
        };
        add(
            "OPS/book.opf",
            &format!(
                r#"<package version="{version}"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>&lt;书&gt;</dc:title><dc:creator>张三</dc:creator><dc:rights>版权</dc:rights></metadata>
        <manifest>{nav}<item id="a" href="one%201.xhtml" media-type="application/xhtml+xml"/><item id="b" href="two.xhtml" media-type="application/xhtml+xml"/></manifest>
        <spine toc="n"><itemref idref="a"/><itemref idref="b"/></spine></package>"#
            ),
        );
        add(
            "OPS/one 1.xhtml",
            r#"<html><head><title>第一章</title></head><body><p id="top">沙<em>漠</em>蘇秦</p><img src="/image.png"/><a href="https://example.org/">外链</a></body></html>"#,
        );
        add(
            "OPS/two.xhtml",
            r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><style><![CDATA[.box{display:flex}]]></style></head><body><div class="box">第二章</div></body></html>"#,
        );
        add("image.png", "abcdef");
        add("a.css", "p{background:url('/image.png')}");
        zip.finish().unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_webepub"))
            .args(extra)
            .arg(&path)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut url = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut url)
            .unwrap();
        std::fs::remove_file(path).unwrap();
        Self(
            child,
            url.trim()
                .trim_start_matches("http://")
                .trim_end_matches('/')
                .into(),
        )
    }
    fn get(&self, path: &str) -> String {
        self.request(path, "")
    }
    fn request(&self, path: &str, headers: &str) -> String {
        let mut stream = TcpStream::connect(&self.1).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: {}\r\n{headers}Connection: close\r\n\r\n",
            self.1
        )
        .unwrap();
        let mut result = String::new();
        stream.read_to_string(&mut result).unwrap();
        result
    }
}
#[test]
fn epub3_reader() {
    let server = Server::start(false, &[]);
    let home = server.get("/");
    for expected in [
        r#"href="/favicon.svg""#,
        "新目录",
        "张三",
        "版权",
        "&lt;书&gt;",
        "/book/OPS/one%201.xhtml#top",
        "开始阅读",
    ] {
        assert!(home.contains(expected), "{home}");
    }
    let icon = server.get("/favicon.svg");
    assert!(icon.contains("content-type: image/svg+xml"));
    assert!(icon.ends_with(include_str!("../asset/icon.svg")));
    let page = server.get("/book/OPS/one%201.xhtml");
    for expected in [
        r#"href="/favicon.svg""#,
        "下一章",
        "/book/image.png",
        "https://example.org/",
        "打印本页",
        "回到首页",
        "data-webepub",
    ] {
        assert!(page.contains(expected), "{page}");
    }
    assert!(!page.contains("上一章"));
    assert!(server.get("/book/OPS/two.xhtml").contains("上一章"));
    let print = server.get("/book/OPS/one%201.xhtml?print=true");
    assert!(print.contains("沙") && !print.contains("data-webepub"));
    assert!(
        server
            .get("/search?key=%E6%B2%99%E6%BC%A0")
            .contains("第一章")
    );
    assert!(!server.get("/search?key=%3Cscript%3E").contains("<script>"));
    assert!(server.get("/book/a.css").contains("url('/book/image.png')"));
    let part = server.request("/book/image.png", "Range: bytes=1-3\r\n");
    assert!(
        part.contains("206 Partial Content") && part.ends_with("bcd"),
        "{part}"
    );
    assert!(server.get("/book/missing").contains("404 Not Found"));
}
#[test]
fn ncx_and_idle_shutdown() {
    let mut server = Server::start(true, &["--auto-close", "--auto-close-timeout", "600ms"]);
    let home = server.get("/");
    assert!(home.contains("旧目录") && home.contains("webepub-activity"));
    for _ in 0..2 {
        std::thread::sleep(Duration::from_millis(350));
        assert!(server.get("/_alive").contains("204 No Content"));
    }
    std::thread::sleep(Duration::from_millis(950));
    assert!(server.0.try_wait().unwrap().unwrap().success());
}

#[test]
fn preserve_xhtml_and_match_chinese_variants() {
    let server = Server::start(false, &["--auto-close"]);
    let home = server.get("/");
    assert_eq!(home.matches("<summary ").count(), 2);
    assert!(home.find("张三").unwrap() < home.find("<details ").unwrap());
    for key in ["苏秦", "蘇秦"] {
        let encoded = url::form_urlencoded::byte_serialize(key.as_bytes()).collect::<String>();
        assert!(
            server
                .get(&format!("/search?key={encoded}"))
                .contains("第一章")
        );
    }
    let page = server.get("/book/OPS/two.xhtml");
    let (headers, body) = page.split_once("\r\n\r\n").unwrap();
    assert!(
        headers.contains("application/xhtml+xml") && headers.contains("content-security-policy")
    );
    let doc = roxmltree::Document::parse(body).unwrap();
    assert_eq!(
        doc.descendants().filter(|e| e.has_tag_name("hr")).count(),
        2
    );
    assert!(body.contains("margin:2em") && body.contains("webepub-activity"));
    assert!(body.contains("<![CDATA[.box{display:flex}]]>"));
}

#[test]
fn remote_opt_in() {
    let server = Server::start(false, &["--allow-remote"]);
    assert!(
        !server
            .get("/book/OPS/two.xhtml")
            .contains("content-security-policy")
    );
}
