use crate::{
    book::{Book, href},
    zh::*,
};
use anyhow::Result;
use ferrous_opencc::{OpenCC, config::BuiltinConfig};
use html_escape::encode_double_quoted_attribute as esc;
use lol_html::{Settings, element, html_content::ContentType, rewrite_str};
use regex::Regex;
use scraper::{Html, Selector};
use std::sync::LazyLock;

// Only run this on our own markup. Publisher elements keep their attributes.
fn ui(markup: &str) -> String {
    rewrite_str(
        markup,
        Settings {
            element_content_handlers: vec![element!("*", |el| {
                el.set_attribute("data-webepub", "")?;
                if !el.has_attribute("id") && !el.has_attribute("class") {
                    el.set_attribute("class", &format!("webepub-{}", el.tag_name()))?;
                }
                Ok(())
            })],
            ..Settings::default()
        },
    )
    .expect("static UI attributes")
}
fn link(path: &str, text: &str) -> String {
    format!(r#"<a href="{}">{}</a>"#, esc(path), esc(text))
}
fn header(print: bool, key: &str) -> String {
    let home = link("/", HOME);
    let print = if print {
        link("?print=true", PRINT)
    } else {
        String::new()
    };
    format!(
        r#"<header id="webepub-header" style="display:flex;align-items:center;gap:1em;flex-wrap:wrap">{home} {print}
    <form style="margin:0 0 0 auto" action="/search" role="search"><input type="search" name="key" aria-label="{SEARCH}" value="{}" required="required" /> <button>{SEARCH}</button></form></header>"#,
        esc(key)
    )
}
const FAVICON: &str = r#"<link rel="icon" type="image/svg+xml" href="/favicon.svg" />"#;

fn page(title: &str, key: &str, body: &str) -> String {
    ui(&format!(
        r#"<!doctype html><html lang="{LANG}"><head><meta charset="utf-8">{FAVICON}<title>{}</title></head><body style="margin:2em">{}<main><h1>{}</h1>{body}</main></body></html>"#,
        esc(title),
        header(false, key),
        esc(title)
    ))
}
pub fn index(book: &Book) -> Result<String> {
    let title = book
        .metadata
        .iter()
        .find(|(k, _)| k == "title")
        .map(|(_, v)| v.as_str())
        .unwrap_or("EPUB");
    let mut body = String::new();
    let mut fields = String::new();
    for (k, v) in &book.metadata {
        match k.as_str() {
            "title" if v == title => (),
            "creator" => body += &format!("<p>{}：{}</p>", field(k), esc(v)),
            _ => fields += &format!("<dt>{}</dt><dd>{}</dd>", esc(field(k)), esc(v)),
        }
    }
    let start = link(&href(&book.spine[0], "")?, START);
    body += &format!(
        "<p>{start}</p><details><summary>{META}</summary><dl>{fields}</dl></details><details><summary>{TOC}</summary><ol>"
    );
    for item in &book.toc {
        body += &format!(
            r#"<li style="margin-inline-start:{}em">{}</li>"#,
            item.depth,
            link(&item.href, &item.name)
        );
    }
    Ok(page(
        title,
        "",
        &format!("{body}</ol></details><p>{ABOUT}</p>"),
    ))
}

fn normalize(text: &str) -> String {
    static CONVERTER: LazyLock<OpenCC> = LazyLock::new(|| {
        OpenCC::from_config(BuiltinConfig::T2s).expect("embedded OpenCC dictionary")
    });
    CONVERTER.convert(text).to_lowercase()
}

pub struct Chapter {
    path: String,
    title: String,
    text: String,
}
pub fn chapters(book: &Book) -> Result<Vec<Chapter>> {
    let body = Selector::parse("body").unwrap();
    let title = Selector::parse("h1,h2,title").unwrap();
    let mut chapters = vec![];
    for path in &book.spine {
        let file = &book.files[path];
        if !file.html() {
            continue;
        }
        let doc = Html::parse_document(std::str::from_utf8(&file.data)?);
        let name = doc
            .select(&title)
            .map(|n| n.text().collect::<String>())
            .find(|s| !s.trim().is_empty())
            .unwrap_or_else(|| path.clone());
        let text = doc
            .select(&body)
            .flat_map(|n| n.descendants())
            .filter_map(|n| {
                let t = n.value().as_text()?;
                (!n.ancestors().any(|p| {
                    p.value()
                        .as_element()
                        .is_some_and(|e| matches!(e.name(), "script" | "style"))
                }))
                .then_some(&t[..])
            })
            .collect::<String>();
        chapters.push(Chapter {
            path: href(path, "")?,
            text: normalize(&format!("{name}\n{text}")),
            title: name,
        });
    }
    Ok(chapters)
}
pub fn search(chapters: &[Chapter], key: &str) -> String {
    let mut results = String::new();
    if key.trim().is_empty() {
        return page(SEARCH, key, EMPTY);
    }
    let needle = normalize(key.trim());
    for chapter in chapters {
        if chapter.text.contains(&needle) {
            results += &format!("<li>{}</li>", link(&chapter.path, &chapter.title));
        }
    }
    if results.is_empty() {
        return page(SEARCH, key, NONE);
    }
    page(SEARCH, key, &format!("<ol>{results}</ol>"))
}

pub fn css(text: &str) -> String {
    static ROOT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)(url\(\s*['"]?|@import\s+['"])/([^/])"#).unwrap());
    ROOT.replace_all(text, "${1}/book/$2").into_owned()
}
fn rewrite_links(source: &str) -> Result<String> {
    static SRCSET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|,\s*)/([^/])").unwrap());
    Ok(rewrite_str(
        source,
        Settings {
            element_content_handlers: vec![
                element!("*", |el| {
                    for attr in [
                        "href",
                        "src",
                        "poster",
                        "data",
                        "xlink:href",
                        "action",
                        "background",
                    ] {
                        if let Some(v) = el.get_attribute(attr)
                            && v.starts_with('/')
                            && !v.starts_with("//")
                        {
                            el.set_attribute(attr, &format!("/book{v}"))?;
                        }
                    }
                    if let Some(v) = el.get_attribute("srcset") {
                        el.set_attribute("srcset", &SRCSET.replace_all(&v, "${1}/book/$2"))?;
                    }
                    if let Some(v) = el.get_attribute("style") {
                        el.set_attribute("style", &css(&v))?;
                    }
                    Ok(())
                }),
                lol_html::text!("style", |chunk| {
                    let replacement = css(chunk.as_str());
                    chunk.replace(&replacement, ContentType::Html);
                    Ok(())
                }),
            ],
            ..Settings::default()
        },
    )?)
}
pub fn document(book: &Book, path: &str, print: bool) -> Result<String> {
    let source = rewrite_links(std::str::from_utf8(&book.files[path].data)?)?;
    if print || !book.files[path].html() {
        return Ok(source);
    }
    let mut links = String::new();
    if let Some(i) = book.spine.iter().position(|p| p == path) {
        if i > 0 {
            links += &link(&href(&book.spine[i - 1], "")?, PREV);
        }
        if let Some(next) = book.spine.get(i + 1) {
            links += &format!(
                r#"<span style="margin-inline-start:auto">{}</span>"#,
                link(&href(next, "")?, NEXT)
            );
        }
    }
    let top = ui(&format!("{}<hr />", header(true, "")));
    let bottom = ui(&format!(
        r#"<hr /><nav id="webepub-navigation" style="display:flex">{links}</nav>"#
    ));
    Ok(rewrite_str(
        &source,
        Settings {
            element_content_handlers: vec![
                element!("head", |el| {
                    el.append(&ui(FAVICON), ContentType::Html);
                    Ok(())
                }),
                element!("body", |el| {
                    let style = el.get_attribute("style").unwrap_or_default();
                    el.set_attribute("style", &format!("{style};margin:2em"))?;
                    el.prepend(&top, ContentType::Html);
                    el.append(&bottom, ContentType::Html);
                    Ok(())
                }),
            ],
            ..Settings::default()
        },
    )?)
}
