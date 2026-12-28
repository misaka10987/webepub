// Simplified Chinese message catalog.
pub const LANG: &str = "zh-CN";
pub const HOME: &str = "回到首页";
pub const PRINT: &str = "打印本页";
pub const SEARCH: &str = "搜索";
pub const START: &str = "开始阅读";
pub const PREV: &str = "上一章";
pub const NEXT: &str = "下一章";
pub const TOC: &str = "目录";
pub const META: &str = "书籍信息";
pub const ABOUT: &str = "本站由 webepub 提供，内容来自本地 EPUB 文件。";
pub const EMPTY: &str = "请输入搜索词。";
pub const NONE: &str = "没有找到匹配的章节。";
pub fn field(key: &str) -> &str {
    match key {
        "title" => "书名",
        "creator" => "作者",
        "rights" => "著作权",
        "publisher" => "出版社",
        "language" => "语言",
        "date" => "日期",
        "description" => "简介",
        "identifier" => "标识符",
        "subject" => "主题",
        "contributor" => "贡献者",
        "dcterms:modified" => "修改时间",
        other => other,
    }
}
