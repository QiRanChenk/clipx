use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Text = 0,
    Link = 1,
    Code = 2,
    Rich = 3,
    Image = 4,
    Files = 5,
}

impl Kind {
    pub fn from_i64(v: i64) -> Self {
        match v {
            1 => Kind::Link,
            2 => Kind::Code,
            3 => Kind::Rich,
            4 => Kind::Image,
            5 => Kind::Files,
            _ => Kind::Text,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Kind::Text => "icons/text.svg",
            Kind::Link => "icons/link.svg",
            Kind::Code => "icons/code.svg",
            Kind::Rich => "icons/rich.svg",
            Kind::Image => "icons/image.svg",
            Kind::Files => "icons/file.svg",
        }
    }

    pub fn is_textual(self) -> bool {
        matches!(self, Kind::Text | Kind::Link | Kind::Code | Kind::Rich)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TypeFilter {
    #[default]
    All,
    Text,
    Link,
    Image,
    Files,
}

impl TypeFilter {
    pub const ALL: [TypeFilter; 5] = [TypeFilter::All, TypeFilter::Text, TypeFilter::Link, TypeFilter::Image, TypeFilter::Files];

    pub fn label(self) -> &'static str {
        match self {
            TypeFilter::All => crate::tr!("全部", "All"),
            TypeFilter::Text => crate::tr!("文本", "Text"),
            TypeFilter::Link => crate::tr!("链接", "Links"),
            TypeFilter::Image => crate::tr!("图片", "Images"),
            TypeFilter::Files => crate::tr!("文件", "Files"),
        }
    }

    pub fn kinds(self) -> &'static [i64] {
        match self {
            TypeFilter::All => &[],
            TypeFilter::Text => &[0, 2, 3],
            TypeFilter::Link => &[1],
            TypeFilter::Image => &[4],
            TypeFilter::Files => &[5],
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppInfo {
    pub id: i64,
    pub key: String,
    pub name: String,
    pub icon: Option<String>,
    pub count: i64,
}

/// A light-weight list row. Full content is loaded on demand.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: i64,
    pub fav: bool,
    pub kind: Kind,
    pub hash: String,
    pub title: Option<String>,
    pub preview: String,
    pub app_id: Option<i64>,
    pub ts: i64,
    pub size: i64,
    pub chars: i64,
    pub lines: i64,
    pub width: i64,
    pub height: i64,
    pub thumb: Option<String>,
    pub image: Option<String>,
    pub starred: bool,
    pub tags: Vec<String>,
    pub group_id: Option<i64>,
    pub paste_count: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Content {
    pub text: String,
    pub html: Option<String>,
    pub rtf: Option<String>,
    pub image: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Group {
    pub id: i64,
    pub name: String,
    pub color: i64,
    pub count: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GroupSel {
    #[default]
    All,
    Ungrouped,
    Id(i64),
}

#[derive(Clone, Debug, Default)]
pub struct Query {
    pub id: Option<i64>,
    pub fav: bool,
    pub text: String,
    pub types: TypeFilter,
    pub apps: Vec<i64>,
    pub group: GroupSel,
}

#[derive(Clone, Debug)]
pub struct CapturedApp {
    pub key: String,
    pub name: String,
    pub path: String,
    pub icon: Option<String>,
}

/// Everything the capture thread extracted from one clipboard change.
#[derive(Clone, Debug)]
pub struct Capture {
    pub kind: Kind,
    pub hash: String,
    pub text: String,
    pub html: Option<String>,
    pub rtf: Option<String>,
    pub image: Option<String>,
    pub thumb: Option<String>,
    pub width: i64,
    pub height: i64,
    pub size: i64,
    pub app: Option<CapturedApp>,
}

pub fn count_lines(s: &str) -> i64 {
    s.lines().count().max(1) as i64
}

/// Very small heuristic: multi-signal check so prose is not flagged as code.
pub fn looks_like_code(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 8 {
        return false;
    }
    let mut score = 0;
    let lines: Vec<&str> = t.lines().collect();
    let tokens = [
        "fn ", "let ", "const ", "function ", "def ", "class ", "import ", "return ", "=>", "->", "#include", "pub ",
        "var ", "public ", "private ", "async ", "await ", "SELECT ", "select ", "sudo ", "cargo ", "npm ", "git ",
        "</", "/>", "::", "&&", "||", "!=", "==",
    ];
    for tok in tokens {
        if t.contains(tok) {
            score += 1;
        }
    }
    let ends = lines.iter().filter(|l| {
        let l = l.trim_end();
        l.ends_with(';') || l.ends_with('{') || l.ends_with('}') || l.ends_with(')')
    });
    let ends = ends.count();
    if lines.len() > 1 && ends * 2 >= lines.len() {
        score += 2;
    }
    if lines.iter().any(|l| l.starts_with("    ") || l.starts_with('\t')) {
        score += 1;
    }
    let cjk = t.chars().filter(|c| ('\u{4e00}'..='\u{9fff}').contains(c)).count();
    if cjk * 4 > t.chars().count() {
        score -= 2;
    }
    score >= 3
}

pub fn looks_like_link(s: &str) -> bool {
    let t = s.trim();
    !t.contains(char::is_whitespace)
        && (t.starts_with("http://") || t.starts_with("https://") || t.starts_with("ftp://") || t.starts_with("mailto:"))
        && t.len() > 8
}

pub fn link_host(s: &str) -> String {
    let t = s.trim();
    let rest = t.split("://").nth(1).unwrap_or(t);
    rest.split(['/', '?', '#']).next().unwrap_or(rest).to_string()
}
