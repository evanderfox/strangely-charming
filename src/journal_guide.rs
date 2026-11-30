//! Player-facing handbook text and item links compiled from VADE_MECUM.txt.
use mod_api::text::{TextClick, TextStyle};
use mod_api::*;

pub struct Page {
    pub title: &'static str,
    pub body: &'static str,
    references: &'static [(usize, usize, usize)],
    icon: Option<&'static str>,
}

// Guide source uses paired ** markers for inline bold emphasis.
fn append_emphasis(mut text: Text, mut plain: &str) -> Text {
    while let Some((before, rest)) = plain.split_once("**") {
        let Some((bold, rest)) = rest.split_once("**") else { break };
        let mut style = TextStyle::default();
        style.bold = Some(true);
        text = text.append(Text::literal(before)).append(Text::literal(bold).with_style(style));
        plain = rest;
    }
    text.append(Text::literal(plain))
}

impl Page {
    pub fn formatted(&self, available: &[usize]) -> Text {
        let mut text = Text::literal("");
        let mut offset = 0;
        for &(start, end, target) in self.references {
            text = append_emphasis(text, &self.body[offset..start]);
            let label = &self.body[start..end];
            if available.contains(&target) {
                let count = label.chars().count().max(1);
                let mut gradient = Text::literal("");
                for (index, ch) in label.chars().enumerate() {
                    let step = (index * 7 / count) as u32;
                    let color = (0x58 + 16 * step, 0x24 + 2 * step, 0x78 + 8 * step);
                    let mut style = TextStyle::default();
                    style.click = Some(TextClick::ChangePage(target as i32 + 1));
                    style.color = Some(format!("#{:02x}{:02x}{:02x}", color.0, color.1, color.2));
                    style.underlined = Some(true);
                    gradient = gradient.append(Text::literal(ch.to_string()).with_style(style));
                }
                text = text.append(gradient);
            } else {
                text = text.append(Text::literal(label));
            }
            offset = end;
        }
        append_emphasis(text, &self.body[offset..])
    }

    pub fn illustration(&self) -> Option<&'static str> {
        self.icon
    }
}

include!("journal_items_data.rs");

pub fn key_label(key: &str) -> String {
    if key.is_empty() || key == "key.keyboard.unknown" {
        "[no hotkey set]".into()
    } else {
        key.trim_start_matches("key.keyboard.")
            .trim_start_matches("key.mouse.")
            .replace('.', " ")
    }
}

pub fn page_for(id: &str) -> Option<usize> {
    LINKS.binary_search_by_key(&id, |&(item, _, _)| item)
        .ok()
        .map(|index| LINKS[index].2)
}

pub fn page(index: usize) -> &'static Page {
    &PAGES[index]
}

pub fn visible(h: &dyn ClientHost) -> Vec<usize> {
    PAGES.iter().enumerate().filter_map(|(index, page)| {
        page.icon.is_none_or(|id| {
            Identifier::parse(id).ok().is_some_and(|key| h.item_key(&key).is_some())
        }).then_some(index)
    }).collect()
}
