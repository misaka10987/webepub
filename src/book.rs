use anyhow::{Context, Result, ensure};
use axum::body::Bytes;
use percent_encoding::percent_decode_str;
use roxmltree::{Document, Node};
use std::{collections::HashMap, fs::File, io::Read, path::Path};
use url::Url;
use zip::ZipArchive;

pub struct Resource {
    pub data: Bytes,
    pub mime: String,
}
impl Resource {
    pub fn html(&self) -> bool {
        matches!(self.mime.as_str(), "application/xhtml+xml" | "text/html")
    }
}
pub struct Entry {
    pub name: String,
    pub href: String,
    pub depth: usize,
}
pub struct Book {
    pub files: HashMap<String, Resource>,
    pub metadata: Vec<(String, String)>,
    pub spine: Vec<String>,
    pub toc: Vec<Entry>,
}

// Resolve references in the archive's own URL space before mounting at /book.
pub fn href(base: &str, reference: &str) -> Result<String> {
    let mut url = Url::parse("https://epub.invalid/")?;
    url.set_path(base);
    let dest = url.join(reference)?;
    ensure!(dest.origin() == url.origin(), "non-local EPUB resource");
    Ok(format!("/book{}", &dest[url::Position::BeforePath..]))
}
fn key(base: &str, reference: &str) -> Result<String> {
    let path = href(base, reference)?;
    Ok(
        percent_decode_str(path[6..].split(['?', '#']).next().unwrap())
            .decode_utf8()?
            .into_owned(),
    )
}
fn xml<'a>(files: &'a HashMap<String, Resource>, path: &str) -> Result<Document<'a>> {
    let data = &files
        .get(path)
        .with_context(|| format!("missing {path}"))?
        .data;
    Ok(Document::parse_with_options(
        std::str::from_utf8(data)?,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .with_context(|| format!("invalid XML in {path}"))?)
}
fn label(node: Node) -> String {
    node.descendants()
        .filter_map(|n| if n.is_text() { n.text() } else { None })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn contents(doc: Document, path: &str, ncx: bool) -> Vec<Entry> {
    let Some(nav) = doc.descendants().find(|n| {
        if ncx {
            n.has_tag_name("navMap")
        } else {
            n.has_tag_name("nav")
                && n.attributes()
                    .any(|a| a.name() == "type" && a.value().split_whitespace().any(|t| t == "toc"))
        }
    }) else {
        return vec![];
    };
    let (item, link, attr) = if ncx {
        ("navPoint", "content", "src")
    } else {
        ("li", "a", "href")
    };
    nav.descendants()
        .filter(|n| n.has_tag_name(link))
        .filter_map(|n| {
            let title = if ncx {
                n.parent()?
                    .children()
                    .find(|c| c.has_tag_name("navLabel"))?
            } else {
                n
            };
            Some(Entry {
                name: label(title),
                href: href(path, n.attribute(attr)?).ok()?,
                depth: n
                    .ancestors()
                    .filter(|p| p.has_tag_name(item))
                    .count()
                    .saturating_sub(1),
            })
        })
        .collect()
}
impl Book {
    pub fn open(path: &Path) -> Result<Self> {
        let mut zip = ZipArchive::new(File::open(path)?)?;
        let mut files = HashMap::new();
        let mut remaining = 512 * 1024 * 1024u64;
        for i in 0..zip.len() {
            let file = zip.by_index(i)?;
            if file.is_dir() {
                continue;
            }
            let name = file.name().to_owned();
            let mut data = Vec::new();
            file.take(remaining + 1).read_to_end(&mut data)?;
            remaining = remaining
                .checked_sub(data.len() as u64)
                .context("EPUB exceeds 512 MiB unpacked")?;
            let mime = mime_guess::from_path(&name)
                .first_or_octet_stream()
                .essence_str()
                .to_owned();
            files.insert(
                name,
                Resource {
                    data: data.into(),
                    mime,
                },
            );
        }
        let container = xml(&files, "META-INF/container.xml")?;
        let path = container
            .descendants()
            .find(|n| n.has_tag_name("rootfile"))
            .and_then(|n| n.attribute("full-path"))
            .context("missing OPF path")?
            .to_owned();
        let opf = xml(&files, &path)?;
        let section = |name: &str| {
            opf.root_element()
                .children()
                .find(|n| n.has_tag_name(name))
                .with_context(|| format!("missing {name}"))
        };
        let metadata = section("metadata")?
            .children()
            .filter(|n| n.is_element())
            .map(|n| {
                (
                    n.attribute("property")
                        .or(n.attribute("name"))
                        .unwrap_or(n.tag_name().name())
                        .to_owned(),
                    n.attribute("content")
                        .map(String::from)
                        .unwrap_or_else(|| label(n)),
                )
            })
            .collect();
        let mut ids = HashMap::new();
        let mut types = Vec::new();
        let mut nav = None;
        for item in section("manifest")?
            .children()
            .filter(|n| n.has_tag_name("item"))
        {
            let Some(reference) = item.attribute("href") else {
                continue;
            };
            let Ok(name) = key(&path, reference) else {
                continue;
            };
            if item
                .attribute("properties")
                .unwrap_or_default()
                .split_whitespace()
                .any(|p| p == "nav")
            {
                nav = Some(name.clone())
            }
            if let Some(id) = item.attribute("id") {
                ids.insert(id, name.clone());
            }
            if let Some(mime) = item.attribute("media-type") {
                types.push((name, mime.to_owned()));
            }
        }
        let order = section("spine")?;
        let spine: Vec<_> = order
            .children()
            .filter(|n| n.has_tag_name("itemref"))
            .filter_map(|n| ids.get(n.attribute("idref")?))
            .filter(|p| files.contains_key(*p))
            .cloned()
            .collect();
        ensure!(!spine.is_empty(), "no readable spine entries");
        let ncx = order.attribute("toc").and_then(|id| ids.get(id));
        let mut toc = vec![];
        for (p, legacy) in [(nav.as_ref(), false), (ncx, true)] {
            if let Some(p) = p
                && let Ok(doc) = xml(&files, p)
            {
                toc = contents(doc, p, legacy);
                if !toc.is_empty() {
                    break;
                }
            }
        }
        if toc.is_empty() {
            for p in &spine {
                toc.push(Entry {
                    name: p.clone(),
                    href: href(p, "")?,
                    depth: 0,
                });
            }
        }
        for (p, mime) in types {
            if let Some(file) = files.get_mut(&p) {
                file.mime = mime;
            }
        }
        Ok(Self {
            files,
            metadata,
            spine,
            toc,
        })
    }
}
