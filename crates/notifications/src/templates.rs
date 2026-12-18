//! Message templates: saved text with `{{placeholders}}` filled in at send time.
//!
//! A placeholder is `{{name}}` where `name` is a lowercase letter followed by
//! up to 31 lowercase letters, digits or underscores. Sending with a template
//! needs a value for every placeholder it uses; values are plain text (control
//! characters removed, at most [`MAX_VALUE_CHARS`]). Unused values are ignored.

use std::collections::{BTreeSet, HashMap};

use kivanta_core::{Error, Result};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::Channel;

pub const MAX_VALUE_CHARS: usize = 200;

/// The placeholder names in `text`, in order of first use.
pub fn placeholders(text: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else { break };
        let name = after[..end].trim();
        if is_name(name) && seen.insert(name.to_owned()) {
            out.push(name.to_owned());
        }
        rest = &after[end + 2..];
    }
    out
}

fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_lowercase())
        && name.len() <= 32
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Checks template text: placeholders must be well formed (`{{` always closed
/// and naming a valid placeholder).
pub fn check_text(field: &'static str, text: &str) -> Result<()> {
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            return Err(Error::validation(field, "has a {{ without a closing }}"));
        };
        let name = after[..end].trim();
        if !is_name(name) {
            return Err(Error::validation(
                field,
                format!(
                    "placeholder {{{{{name}}}}} must be lowercase letters, digits or _ and start with a letter"
                ),
            ));
        }
        rest = &after[end + 2..];
    }
    Ok(())
}

/// Fills every placeholder in `text` from `values`. Missing values fail with
/// one validation error naming them all.
pub fn render(text: &str, values: &HashMap<String, String>) -> Result<String> {
    let missing: Vec<String> = placeholders(text)
        .into_iter()
        .filter(|p| !values.contains_key(p))
        .collect();
    if !missing.is_empty() {
        return Err(Error::validation(
            "variables",
            format!("needs a value for {}", missing.join(", ")),
        ));
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let name = after[..end].trim();
        match values.get(name) {
            Some(v) if is_name(name) => out.push_str(&clean_value(v)),
            _ => out.push_str(&rest[start..start + 2 + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// For previews: fills each placeholder from `values`, showing `[name]` for
/// any without a value, so the text never fails to render.
pub fn fill_for_preview(text: &str, values: &HashMap<String, String>) -> String {
    let mut all = values.clone();
    for p in placeholders(text) {
        all.entry(p.clone()).or_insert_with(|| format!("[{p}]"));
    }
    render(text, &all).unwrap_or_else(|_| text.to_owned())
}

fn clean_value(v: &str) -> String {
    v.chars()
        .filter(|c| !c.is_control())
        .take(MAX_VALUE_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// A template as stored.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TemplateRow {
    pub id: Uuid,
    pub channel: Channel,
    pub subject: Option<String>,
    pub body: String,
}

/// A live (not deleted) template the organisation can use: its own or one of
/// Kivanta's defaults.
pub async fn load(conn: &mut PgConnection, organization_id: Uuid, id: Uuid) -> Result<TemplateRow> {
    sqlx::query_as(
        "SELECT id, channel, subject, body FROM message_templates
          WHERE id = $1 AND (organization_id = $2 OR organization_id IS NULL)
            AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(organization_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| Error::validation("template_id", "is not one of this organisation's templates"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vals(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect()
    }

    #[test]
    fn finds_and_fills_placeholders() {
        let t = "Hi {{name}}, UGX {{ amount }} is due. {{name}}!";
        assert_eq!(placeholders(t), vec!["name", "amount"]);
        assert_eq!(
            render(
                t,
                &vals(&[("name", "Jane"), ("amount", "5,000"), ("x", "y")])
            )
            .expect("ok"),
            "Hi Jane, UGX 5,000 is due. Jane!"
        );
        assert!(render(t, &vals(&[("name", "Jane")])).is_err());
    }

    #[test]
    fn values_are_plain_text() {
        let out = render("{{a}}", &vals(&[("a", "line\nbreak\u{7}")])).expect("ok");
        assert_eq!(out, "linebreak");
        assert_eq!(
            render("{{a}}", &vals(&[("a", &"x".repeat(500))]))
                .expect("ok")
                .len(),
            MAX_VALUE_CHARS
        );
    }

    #[test]
    fn checks_text() {
        assert!(check_text("body", "Hi {{name}}").is_ok());
        assert!(check_text("body", "Hi {{Name}}").is_err());
        assert!(check_text("body", "Hi {{name").is_err());
        assert!(check_text("body", "Price {{ 5 }}").is_err());
        assert!(check_text("body", "No placeholders").is_ok());
    }
}
