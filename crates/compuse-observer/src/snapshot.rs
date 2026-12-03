use compuse_agent::{RawSnapshot, Role};

use crate::observer::Line;

fn carries_content(role: Role) -> bool {
    matches!(
        role,
        Role::Text
            | Role::Heading
            | Role::ListItem
            | Role::Cell
            | Role::TreeItem
            | Role::Link
            | Role::Group
            | Role::Document
            | Role::Edit
            | Role::Other
    )
}

pub fn lines_from_snapshot(snapshot: &RawSnapshot) -> Vec<Line> {
    let elements = &snapshot.elements;
    let mut lines: Vec<Line> = Vec::new();
    for (index, element) in elements.iter().enumerate() {
        if element.is_password {
            lines.push(Line {
                text: String::new(),
                author: None,
                from_user: false,
                is_password: true,
            });
            continue;
        }
        if !carries_content(element.role) {
            continue;
        }
        let text = match element.role {
            Role::Edit | Role::Document => element.value.as_deref().unwrap_or_default(),
            _ => {
                let is_leaf = elements
                    .get(index + 1)
                    .is_none_or(|next| next.depth <= element.depth);
                if !is_leaf {
                    continue;
                }
                element.name.as_str()
            }
        };
        let text = text.trim();
        if text.is_empty() || lines.last().is_some_and(|last| last.text == text) {
            continue;
        }
        lines.push(Line::plain(text));
    }
    lines
}
