//! Format-preserving edits to a TOML config file, such as Codex's
//! `~/.codex/config.toml`, through `toml_edit`'s document model: comments,
//! key order and whitespace outside the edited key or entry stay as they
//! were.
//!
//! Two kinds of edit, both recorded as a [`KeyEdit`] so Undo can reverse one
//! change on its own:
//!
//! - a key, by its path of table keys (like [`ConfigDoc`](crate::config_doc)
//!   for JSON): [`TomlDoc::set`];
//! - one entry of an array of tables, such as a `[[skills.config]]` rule:
//!   [`TomlDoc::push_entry`] and [`TomlDoc::remove_entry`]. The edit's path
//!   names the array, its `before` / `after` hold the entry as a JSON object,
//!   and its `element` says where it sat.

use crate::config_doc::KeyEdit;
use serde_json::{Map, Value};
use std::cell::RefCell;
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table};

/// A parsed TOML file, ready for format-preserving edits.
pub(crate) struct TomlDoc {
    doc: RefCell<DocumentMut>,
}

impl TomlDoc {
    /// Parses `text` (`None` when the file doesn't exist yet, which reads as
    /// an empty file).
    pub(crate) fn parse(text: Option<&str>) -> Result<TomlDoc, String> {
        let doc = text
            .unwrap_or("")
            .parse::<DocumentMut>()
            .map_err(|e| e.to_string())?;
        Ok(TomlDoc {
            doc: RefCell::new(doc),
        })
    }

    /// The value at `path` as JSON (tables as objects, arrays of tables as
    /// arrays of objects), if every key on the way exists.
    pub(crate) fn get(&self, path: &[String]) -> Option<Value> {
        let doc = self.doc.borrow();
        let mut item = doc.as_item();
        for key in path {
            item = item.get(key.as_str())?;
        }
        to_json(item)
    }

    /// Sets the key at `path` to `value`, or removes it when `value` is
    /// `None`, creating parent tables as needed. Returns the edit made, or
    /// `None` when the key already had that value.
    pub(crate) fn set(
        &self,
        path: &[String],
        value: Option<Value>,
    ) -> Result<Option<KeyEdit>, String> {
        let before = self.get(path);
        if before == value {
            return Ok(None);
        }
        let (key, parents) = path.split_last().ok_or("an empty key path")?;
        let mut edit = key_edit(path.to_vec(), before, value.clone());
        let mut doc = self.doc.borrow_mut();
        match value {
            Some(value) => {
                let (table, created) = table_at_or_create(doc.as_table_mut(), parents)?;
                edit.created_parents = created;
                insert_keeping_decor(table, key, to_toml(&value)?);
            }
            None => {
                let table =
                    table_at(doc.as_table_mut(), parents).ok_or("a parent isn't a table")?;
                table.remove(key).ok_or("the key isn't there")?;
            }
        }
        Ok(Some(edit))
    }

    /// The entries of the array of tables at `path`, as JSON objects. Empty
    /// when there's no such array.
    pub(crate) fn entries(&self, path: &[String]) -> Vec<Map<String, Value>> {
        match self.get(path) {
            Some(Value::Array(items)) => items
                .into_iter()
                .filter_map(|item| match item {
                    Value::Object(map) => Some(map),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Appends `entry` to the array of tables at `path`, creating the array
    /// and its parent tables as needed.
    pub(crate) fn push_entry(
        &self,
        path: &[String],
        entry: Map<String, Value>,
    ) -> Result<KeyEdit, String> {
        let (key, parents) = path.split_last().ok_or("an empty key path")?;
        let mut doc = self.doc.borrow_mut();
        let (table, mut created) = table_at_or_create(doc.as_table_mut(), parents)?;
        if table.get(key).is_none() {
            table.insert(key, Item::ArrayOfTables(ArrayOfTables::new()));
            created += 1;
        }
        let array = table
            .get_mut(key)
            .and_then(Item::as_array_of_tables_mut)
            .ok_or_else(|| format!("{key} isn't an array of tables"))?;
        let index = array.len();
        array.push(to_table(&entry)?);
        let mut edit = key_edit(path.to_vec(), None, Some(Value::Object(entry)));
        edit.element = Some(index);
        edit.created_parents = created;
        Ok(edit)
    }

    /// Removes entry `index` of the array of tables at `path`.
    pub(crate) fn remove_entry(&self, path: &[String], index: usize) -> Result<KeyEdit, String> {
        let entry = self
            .entries(path)
            .into_iter()
            .nth(index)
            .ok_or("the entry isn't there")?;
        let mut doc = self.doc.borrow_mut();
        array_at(doc.as_table_mut(), path)
            .ok_or("the entry isn't there")?
            .remove(index);
        let mut edit = key_edit(path.to_vec(), Some(Value::Object(entry)), None);
        edit.element = Some(index);
        Ok(edit)
    }

    /// Reverses `edit`, provided the file still has what the edit left.
    /// Otherwise fails without changing anything.
    pub(crate) fn reverse(&self, edit: &KeyEdit) -> Result<(), String> {
        if edit.element.is_some() {
            return self.reverse_entry(edit);
        }
        if self.get(&edit.path) != edit.after {
            return Err(format!("{} has changed since", edit.path.join(".")));
        }
        let (key, parents) = edit.path.split_last().ok_or("an empty key path")?;
        let mut doc = self.doc.borrow_mut();
        let root = doc.as_table_mut();
        match &edit.before {
            None => {
                let table = table_at(root, parents).ok_or("a parent isn't a table")?;
                table.remove(key);
                remove_empty_parents(root, parents, edit.created_parents);
            }
            Some(before) => {
                let (table, _) = table_at_or_create(root, parents)?;
                // A removed empty table comes back as a table, not `x = {}`.
                match before {
                    Value::Object(map) if map.is_empty() => {
                        table.insert(key, Item::Table(Table::new()));
                    }
                    other => insert_keeping_decor(table, key, to_toml(other)?),
                }
            }
        }
        Ok(())
    }

    fn reverse_entry(&self, edit: &KeyEdit) -> Result<(), String> {
        let changed = || format!("{} has changed since", edit.path.join("."));
        let entries = self.entries(&edit.path);
        match (&edit.before, &edit.after) {
            (None, Some(Value::Object(added))) => {
                // Prefer the entry where it was added; else the last equal one.
                let at = edit
                    .element
                    .filter(|&i| entries.get(i) == Some(added))
                    .or_else(|| entries.iter().rposition(|e| e == added))
                    .ok_or_else(changed)?;
                let mut doc = self.doc.borrow_mut();
                let root = doc.as_table_mut();
                let array = array_at(root, &edit.path).ok_or_else(changed)?;
                array.remove(at);
                if array.is_empty() && edit.created_parents > 0 {
                    let (key, parents) = edit.path.split_last().ok_or("an empty key path")?;
                    if let Some(table) = table_at(root, parents) {
                        table.remove(key);
                    }
                    remove_empty_parents(root, parents, edit.created_parents - 1);
                }
            }
            (Some(Value::Object(removed)), None) => {
                let at = edit.element.unwrap_or(usize::MAX).min(entries.len());
                let table = to_table(removed)?;
                let mut doc = self.doc.borrow_mut();
                let (key, parents) = edit.path.split_last().ok_or("an empty key path")?;
                let (parent, _) = table_at_or_create(doc.as_table_mut(), parents)?;
                if parent.get(key).is_none() {
                    parent.insert(key, Item::ArrayOfTables(ArrayOfTables::new()));
                }
                parent
                    .get_mut(key)
                    .and_then(Item::as_array_of_tables_mut)
                    .ok_or_else(changed)?
                    .insert(at, table);
            }
            _ => return Err("not an entry edit".to_owned()),
        }
        Ok(())
    }

    /// The file's text after the edits.
    pub(crate) fn text(&self) -> String {
        self.doc.borrow().to_string()
    }
}

fn key_edit(path: Vec<String>, before: Option<Value>, after: Option<Value>) -> KeyEdit {
    KeyEdit {
        path,
        before,
        after,
        index: None,
        created_parents: 0,
        element: None,
    }
}

/// Checks `text` is valid TOML.
pub(crate) fn validate(text: &str) -> Result<(), String> {
    text.parse::<DocumentMut>()
        .map(drop)
        .map_err(|e| e.to_string())
}

fn table_at<'a>(root: &'a mut Table, path: &[String]) -> Option<&'a mut Table> {
    let mut table = root;
    for key in path {
        table = table.get_mut(key)?.as_table_mut()?;
    }
    Some(table)
}

fn array_at<'a>(root: &'a mut Table, path: &[String]) -> Option<&'a mut ArrayOfTables> {
    let (key, parents) = path.split_last()?;
    table_at(root, parents)?
        .get_mut(key)?
        .as_array_of_tables_mut()
}

/// Sets `key` in `table` to `value`, keeping the spaces and comment around
/// the value it replaces (`enabled = true # too chatty` stays commented), as
/// Codex's own editor does.
fn insert_keeping_decor(table: &mut Table, key: &str, mut value: toml_edit::Value) {
    if let Some(Item::Value(old)) = table.get(key) {
        *value.decor_mut() = old.decor().clone();
    }
    table.insert(key, Item::Value(value));
}

/// The table at `path`, creating missing ones (implicit, so a table that only
/// holds other tables gets no header of its own); with how many it made.
fn table_at_or_create<'a>(
    root: &'a mut Table,
    path: &[String],
) -> Result<(&'a mut Table, usize), String> {
    let mut table = root;
    let mut created = 0;
    for key in path {
        if table.get(key).is_none() {
            let mut new = Table::new();
            new.set_implicit(true);
            table.insert(key, Item::Table(new));
            created += 1;
        }
        table = table
            .get_mut(key)
            .and_then(Item::as_table_mut)
            .ok_or_else(|| format!("{key} isn't a table"))?;
    }
    Ok((table, created))
}

/// Removes up to `count` of the innermost tables on `path` while they're
/// empty, innermost first.
fn remove_empty_parents(root: &mut Table, path: &[String], count: usize) {
    for depth in 0..count.min(path.len()) {
        let level = path.len() - depth;
        let empty = table_at(root, &path[..level]).is_some_and(|t| t.is_empty());
        if !empty {
            break;
        }
        if let Some(container) = table_at(root, &path[..level - 1]) {
            container.remove(&path[level - 1]);
        }
    }
}

fn to_table(entry: &Map<String, Value>) -> Result<Table, String> {
    let mut table = Table::new();
    for (key, value) in entry {
        table.insert(key, Item::Value(to_toml(value)?));
    }
    Ok(table)
}

fn to_toml(value: &Value) -> Result<toml_edit::Value, String> {
    Ok(match value {
        Value::Null => return Err("TOML has no null".to_owned()),
        Value::Bool(b) => (*b).into(),
        Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => i.into(),
            (None, Some(f)) => f.into(),
            _ => return Err(format!("{n} doesn't fit in TOML")),
        },
        Value::String(s) => basic_string(s)?,
        Value::Array(items) => {
            let mut array = toml_edit::Array::new();
            for item in items {
                array.push(to_toml(item)?);
            }
            toml_edit::Value::Array(array)
        }
        Value::Object(map) => {
            let mut table = toml_edit::InlineTable::new();
            for (key, value) in map {
                table.insert(key, to_toml(value)?);
            }
            toml_edit::Value::InlineTable(table)
        }
    })
}

/// `s` as a TOML basic string (`"..."`). `toml_edit` would pick a literal
/// string (`'...'`) for text with backslashes, such as a Windows path; a basic
/// string reads the same on every OS and matches Codex's docs. JSON's string
/// escapes are all valid in a TOML basic string.
fn basic_string(s: &str) -> Result<toml_edit::Value, String> {
    let raw = serde_json::to_string(s).map_err(|e| e.to_string())?;
    let mut value: toml_edit::Value = raw
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    value.decor_mut().clear();
    Ok(value)
}

fn to_json(item: &Item) -> Option<Value> {
    match item {
        Item::None => None,
        Item::Value(value) => Some(value_to_json(value)),
        Item::Table(table) => Some(Value::Object(
            table
                .iter()
                .filter_map(|(k, v)| Some((k.to_owned(), to_json(v)?)))
                .collect(),
        )),
        Item::ArrayOfTables(array) => Some(Value::Array(
            array
                .iter()
                .map(|table| {
                    Value::Object(
                        table
                            .iter()
                            .filter_map(|(k, v)| Some((k.to_owned(), to_json(v)?)))
                            .collect(),
                    )
                })
                .collect(),
        )),
    }
}

fn value_to_json(value: &toml_edit::Value) -> Value {
    match value {
        toml_edit::Value::String(s) => Value::from(s.value().as_str()),
        toml_edit::Value::Integer(i) => Value::from(*i.value()),
        toml_edit::Value::Float(f) => Value::from(*f.value()),
        toml_edit::Value::Boolean(b) => Value::from(*b.value()),
        toml_edit::Value::Datetime(d) => Value::from(d.value().to_string()),
        toml_edit::Value::Array(array) => Value::Array(array.iter().map(value_to_json).collect()),
        toml_edit::Value::InlineTable(table) => Value::Object(
            table
                .iter()
                .map(|(k, v)| (k.to_owned(), value_to_json(v)))
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|k| k.to_string()).collect()
    }

    fn rule(selector: (&str, &str), enabled: bool) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert(selector.0.to_owned(), Value::from(selector.1));
        map.insert("enabled".to_owned(), Value::from(enabled));
        map
    }

    const COMMENTED: &str = r#"# Codex settings. Edited by hand; keep the comments.
model = "gpt-5-codex"

[mcp_servers.weather]
command = "npx"
args = ["-y", "weather-mcp@1.4.2"] # pinned on purpose

# Skills I keep off.
[[skills.config]]
path = "/home/me/.agents/skills/a/SKILL.md"
enabled = false
"#;

    #[test]
    fn pushing_an_entry_appends_it_after_the_others_and_touches_nothing_else() {
        let doc = TomlDoc::parse(Some(COMMENTED)).unwrap();

        doc.push_entry(&path(&["skills", "config"]), rule(("name", "b"), false))
            .unwrap();

        assert_eq!(
            doc.text(),
            format!("{COMMENTED}\n[[skills.config]]\nname = \"b\"\nenabled = false\n")
        );
    }

    #[test]
    fn reversing_a_pushed_entry_puts_back_the_exact_bytes() {
        let doc = TomlDoc::parse(Some(COMMENTED)).unwrap();
        let edit = doc
            .push_entry(&path(&["skills", "config"]), rule(("name", "b"), false))
            .unwrap();

        let doc = TomlDoc::parse(Some(&doc.text())).unwrap();
        doc.reverse(&edit).unwrap();

        assert_eq!(doc.text(), COMMENTED);
    }

    #[test]
    fn pushing_into_a_file_without_skills_creates_the_array_and_reversing_removes_it() {
        let original =
            "# mine\nmodel = \"gpt-5-codex\"\n\n[projects.\"/x\"]\ntrust_level = \"trusted\"\n";
        let doc = TomlDoc::parse(Some(original)).unwrap();
        let edit = doc
            .push_entry(
                &path(&["skills", "config"]),
                rule(("path", "/s/SKILL.md"), false),
            )
            .unwrap();
        assert_eq!(
            doc.text(),
            format!("{original}\n[[skills.config]]\npath = \"/s/SKILL.md\"\nenabled = false\n")
        );

        let doc = TomlDoc::parse(Some(&doc.text())).unwrap();
        doc.reverse(&edit).unwrap();

        assert_eq!(doc.text(), original);
    }

    #[test]
    fn removing_an_entry_and_reversing_it_puts_the_entry_back_in_place() {
        let doc = TomlDoc::parse(Some(COMMENTED)).unwrap();
        doc.push_entry(&path(&["skills", "config"]), rule(("name", "b"), false))
            .unwrap();
        let two = doc.text();
        let doc = TomlDoc::parse(Some(&two)).unwrap();

        let edit = doc.remove_entry(&path(&["skills", "config"]), 0).unwrap();
        assert_eq!(doc.entries(&path(&["skills", "config"])).len(), 1);
        assert!(!doc.text().contains("/a/SKILL.md"));
        assert!(doc.text().starts_with("# Codex settings."));

        let doc = TomlDoc::parse(Some(&doc.text())).unwrap();
        doc.reverse(&edit).unwrap();
        assert_eq!(
            doc.entries(&path(&["skills", "config"])),
            vec![
                rule(("path", "/home/me/.agents/skills/a/SKILL.md"), false),
                rule(("name", "b"), false)
            ]
        );
    }

    #[test]
    fn reversing_refuses_when_the_entry_is_gone() {
        let doc = TomlDoc::parse(Some(COMMENTED)).unwrap();
        let edit = doc
            .push_entry(&path(&["skills", "config"]), rule(("name", "b"), false))
            .unwrap();
        doc.remove_entry(&path(&["skills", "config"]), 1).unwrap();
        let text = doc.text();

        assert!(doc.reverse(&edit).is_err());
        assert_eq!(doc.text(), text);
    }

    #[test]
    fn setting_a_key_and_reversing_it_puts_back_the_exact_bytes() {
        let doc = TomlDoc::parse(Some(COMMENTED)).unwrap();
        let edit = doc
            .set(
                &path(&["mcp_servers", "weather", "enabled"]),
                Some(Value::from(false)),
            )
            .unwrap()
            .unwrap();
        assert!(doc.text().contains(
            "args = [\"-y\", \"weather-mcp@1.4.2\"] # pinned on purpose\nenabled = false\n"
        ));
        assert_eq!(
            doc.get(&path(&["mcp_servers", "weather", "enabled"])),
            Some(Value::from(false))
        );

        let doc = TomlDoc::parse(Some(&doc.text())).unwrap();
        doc.reverse(&edit).unwrap();

        assert_eq!(doc.text(), COMMENTED);
    }

    #[test]
    fn strings_are_written_as_basic_strings_even_with_backslashes() {
        // Windows paths: the same quoting as the docs' examples and the
        // entries people write by hand.
        let doc = TomlDoc::parse(None).unwrap();

        doc.push_entry(
            &path(&["skills", "config"]),
            rule(
                ("path", r#"C:\Users\me\.agents\skills\a "b"\SKILL.md"#),
                false,
            ),
        )
        .unwrap();

        assert_eq!(
            doc.text(),
            "[[skills.config]]\npath = \"C:\\\\Users\\\\me\\\\.agents\\\\skills\\\\a \\\"b\\\"\\\\SKILL.md\"\nenabled = false\n"
        );
    }

    #[test]
    fn text_that_is_not_toml_is_refused() {
        assert!(TomlDoc::parse(Some("[[skills.config]\n")).is_err());
        assert!(validate("a = ").is_err());
        assert!(TomlDoc::parse(None).is_ok());
    }
}
