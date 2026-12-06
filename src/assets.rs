use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

/// SVG icons compiled into the binary.
pub struct Assets;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../assets/icons/", $name)) as &[u8])),*]
    };
}

static ICONS: &[(&str, &[u8])] = icons![
    "alert.svg", "arrow-down.svg", "arrow-up.svg", "chat.svg", "check.svg", "chev.svg", "chev-left.svg",
    "chev-right.svg", "clock.svg", "code.svg", "copy.svg", "db.svg", "edit.svg", "eye.svg", "file.svg",
    "filter.svg", "folder.svg", "gear.svg", "grip.svg", "image.svg", "info.svg", "key.svg", "link.svg",
    "lock.svg", "logo.svg", "monitor.svg", "palette.svg", "paste.svg", "pause.svg", "pen.svg", "play.svg",
    "plus.svg", "rich.svg", "search.svg", "shield.svg", "smile.svg", "star.svg", "star-fill.svg", "tag.svg",
    "text.svg", "trash.svg", "x.svg", "pin.svg", "pin-fill.svg", "zoom-in.svg", "zoom-out.svg", "download.svg", "maximize.svg",
];

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let name = path.strip_prefix("icons/").unwrap_or(path);
        Ok(ICONS.iter().find(|(n, _)| *n == name).map(|(_, b)| Cow::Borrowed(*b)))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .map(|(n, _)| SharedString::from(format!("icons/{n}")))
            .filter(|p| p.starts_with(path))
            .collect())
    }
}
