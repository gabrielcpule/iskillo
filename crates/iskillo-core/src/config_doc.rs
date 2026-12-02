//! Format-preserving edits to a Harness's config file.
//!
//! An edit changes one key and nothing else: comments, key order, indentation
//! and every other byte stay as they were. Files are never parsed and
//! reserialised. JSON (Claude Code) and JSONC (OpenCode) are edited through
//! the same concrete syntax tree, which keeps comments and trailing commas.
//! TOML (Codex) is edited through `toml_edit`'s document model, in
//! [`TomlDoc`], which [`ConfigDoc`] forwards to.
//!
//! Each edit is recorded as a [`KeyEdit`]: the key's path, its value before
//! and after, and enough about where it sat to put it back exactly, so Undo
//! can reverse one change even after later changes to the same file.

use jsonc_parser::cst::{CstArray, CstInputValue, CstObject, CstObjectProp, CstRootNode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::RefCell;

use crate::parse;
use crate::toml_doc::TomlDoc;

/// A config file's syntax.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    /// Strict JSON, such as Claude Code's `settings.json`.
    Json,
    /// JSON with comments and trailing commas, such as OpenCode's
    /// `opencode.jsonc`.
    Jsonc,
    /// TOML, such as Codex's `config.toml`, edited by [`TomlDoc`].
    Toml,
    /// Plain lines of text, such as git's `info/exclude`: edits add or take
    /// out whole lines ([`ConfigDoc::add_line`]).
    Lines,
}

/// One key's change in a config file. `None` means the key is absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyEdit {
    /// Object keys from the top of the file, such as
    /// `["skillOverrides", "chart-maker"]`.
    pub path: Vec<String>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    /// Where a removed key sat among its siblings, so it can be put back
    /// there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) index: Option<usize>,
    /// How many of the key's parent objects this edit created, so reversing
    /// it removes them again. For an element edit, the array counts too.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(crate) created_parents: usize,
    /// Set when the edit adds or removes one element of the array at `path`
    /// rather than changing a key: where the element was put or taken from.
    /// `before` and `after` are then that element (`None` when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) element: Option<usize>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// A parsed config file, ready for format-preserving edits.
pub(crate) struct ConfigDoc {
    format: Format,
    root: CstRootNode,
    /// The document when `format` is TOML. `get`, `set`, `reverse` and
    /// `text` forward to it; TOML's entry edits are [`TomlDoc`]'s own.
    toml: Option<TomlDoc>,
    /// The text when `format` is [`Format::Lines`].
    lines: Option<RefCell<String>>,
    /// What `text` puts back when `format` is JSONC: what OpenCode reads but
    /// the tree can't hold (see [`parse::as_opencode_reads`]).
    restore: parse::Restore,
}

impl ConfigDoc {
    /// Parses `text` (the file's contents; `None` when it doesn't exist yet,
    /// which reads as an empty object). Fails when it isn't valid in
    /// `format` or its top level isn't an object.
    pub(crate) fn parse(format: Format, text: Option<&str>) -> Result<ConfigDoc, String> {
        if format == Format::Toml {
            return Ok(ConfigDoc {
                format,
                root: parse::jsonc_tree("")?,
                toml: Some(TomlDoc::parse(text)?),
                lines: None,
                restore: parse::Restore::default(),
            });
        }
        if format == Format::Lines {
            return Ok(ConfigDoc {
                format,
                root: parse::jsonc_tree("")?,
                toml: None,
                lines: Some(RefCell::new(text.unwrap_or("").to_owned())),
                restore: parse::Restore::default(),
            });
        }
        let text = text.unwrap_or("");
        if !text.trim().is_empty() {
            validate(format, text)?;
        }
        let (root, restore) = match format {
            Format::Jsonc => parse::opencode_tree(text)?,
            _ => (parse::jsonc_tree(text)?, parse::Restore::default()),
        };
        if root.value().is_some() && root.object_value().is_none() {
            return Err("its top level isn't an object".to_owned());
        }
        Ok(ConfigDoc {
            format,
            root,
            toml: None,
            lines: None,
            restore,
        })
    }

    /// Adds `line` at the end of a [`Format::Lines`] file, starting a new
    /// line first if the last one isn't finished.
    pub(crate) fn add_line(&self, line: &str) -> Result<KeyEdit, String> {
        let text = self.lines.as_ref().ok_or("not a file of lines")?;
        let mut text = text.borrow_mut();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        let index = text.lines().count();
        text.push_str(line);
        text.push('\n');
        Ok(KeyEdit {
            path: Vec::new(),
            before: None,
            after: Some(Value::from(line)),
            index: None,
            created_parents: 0,
            element: Some(index),
        })
    }

    /// Reverses a line edit: takes out the line it added, if it's still
    /// there, and leaves every other byte as it is.
    fn reverse_line(&self, text: &RefCell<String>, edit: &KeyEdit) -> Result<(), String> {
        let (None, Some(Value::String(added))) = (&edit.before, &edit.after) else {
            return Err("not an added line".to_owned());
        };
        let mut text = text.borrow_mut();
        let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
        let same = |n: &usize| lines[*n].trim_end_matches(['\r', '\n']) == *added;
        let found = edit
            .element
            .filter(|n| *n < lines.len() && same(n))
            .or_else(|| (0..lines.len()).rev().find(same));
        if let Some(found) = found {
            lines.remove(found);
            *text = lines.concat();
        }
        Ok(())
    }

    /// The value at `path`, if every key on the way exists.
    pub(crate) fn get(&self, path: &[String]) -> Option<Value> {
        if let Some(toml) = &self.toml {
            return toml.get(path);
        }
        self.get_as_parsed(path)
            .map(|value| self.restore.readable(value))
    }

    /// The value at `path` as the tree holds it, stand-ins and all.
    fn get_as_parsed(&self, path: &[String]) -> Option<Value> {
        let (key, parents) = path.split_last()?;
        let object = self.object_at(parents)?;
        object.get(key)?.value()?.to_serde_value()
    }

    /// Refuses an edit along a path with an `{env:…}` key (OpenCode fills
    /// those in, inside a string too, so iskillo can't know which key it
    /// would change or whether a new one would clash) or a key read through
    /// any other stand-in (a lone surrogate reads as U+FFFD).
    fn plain_path(&self, path: &[String]) -> Result<(), String> {
        let read_through = |key: &String| {
            key.contains("{env:")
                || key.contains('\u{fffd}')
                || self.restore.holds_stand_in(&Value::String(key.clone()))
        };
        if self.format == Format::Jsonc && path.iter().any(read_through) {
            return Err(parse::ENV_VALUE.to_owned());
        }
        Ok(())
    }

    /// Refuses an edit that would change, remove or copy a value read
    /// through a stand-in (an `{env:…}` OpenCode fills in).
    fn untouched(&self, value: Option<&Value>) -> Result<(), String> {
        match value {
            Some(value) if self.restore.holds_stand_in(value) => Err(parse::ENV_VALUE.to_owned()),
            _ => Ok(()),
        }
    }

    /// Sets the key at `path` to `value`, or removes it when `value` is
    /// `None`, creating parent objects as needed. Returns the edit made, or
    /// `None` when the key already had that value.
    pub(crate) fn set(
        &self,
        path: &[String],
        value: Option<Value>,
    ) -> Result<Option<KeyEdit>, String> {
        if let Some(toml) = &self.toml {
            return toml.set(path, value);
        }
        if self.lines.is_some() {
            return Err("a file of lines has no keys".to_owned());
        }
        self.plain_path(path)?;
        self.untouched(self.get_as_parsed(path).as_ref())?;
        self.untouched(value.as_ref())?;
        let before = self.get(path);
        if before == value {
            return Ok(None);
        }
        let (key, parents) = path.split_last().ok_or("an empty key path")?;
        let mut edit = KeyEdit {
            path: path.to_vec(),
            before,
            after: value.clone(),
            index: None,
            created_parents: 0,
            element: None,
        };
        match value {
            Some(value) => {
                let (object, created) = self.object_at_or_create(parents)?;
                edit.created_parents = created;
                match object.get(key) {
                    Some(prop) => prop.set_value(input(&value)),
                    None => {
                        object.append(key, input(&value));
                    }
                }
            }
            None => {
                let object = self.object_at(parents).ok_or("a parent isn't an object")?;
                let (index, prop) = find(&object, key).ok_or("the key isn't there")?;
                edit.index = Some(index);
                prop.remove();
            }
        }
        Ok(Some(edit))
    }

    /// The elements of the array at `path`; empty when there's none.
    pub(crate) fn elements(&self, path: &[String]) -> Vec<Value> {
        self.array_at(path)
            .map(|array| {
                array
                    .elements()
                    .iter()
                    .filter_map(|element| element.to_serde_value())
                    .map(|value| self.restore.readable(value))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Appends `value` to the array at `path`, creating the array (and its
    /// parent objects) when missing.
    pub(crate) fn push_element(&self, path: &[String], value: Value) -> Result<KeyEdit, String> {
        self.plain_path(path)?;
        self.untouched(Some(&value))?;
        // A list OpenCode fills in from `{env:…}` isn't one iskillo can add
        // to (an `{env:…}` element in a real list stays as it is).
        if let Some(value) = self.get_as_parsed(path)
            && !value.is_array()
        {
            self.untouched(Some(&value))?;
        }
        let (key, parents) = path.split_last().ok_or("an empty key path")?;
        let (object, mut created) = self.object_at_or_create(parents)?;
        if object.get(key).is_none() {
            created += 1;
        }
        let array = object
            .array_value_or_create(key)
            .ok_or_else(|| format!("{key} isn't a list"))?;
        let index = array.elements().len();
        array.append(input(&value));
        Ok(KeyEdit {
            path: path.to_vec(),
            before: None,
            after: Some(value),
            index: None,
            created_parents: created,
            element: Some(index),
        })
    }

    /// Removes element `index` of the array at `path`.
    pub(crate) fn remove_element(&self, path: &[String], index: usize) -> Result<KeyEdit, String> {
        self.plain_path(path)?;
        let array = self.array_at(path).ok_or("the list isn't there")?;
        let element = array
            .elements()
            .into_iter()
            .nth(index)
            .ok_or("the element isn't there")?;
        let before = element.to_serde_value();
        self.untouched(before.as_ref())?;
        element.remove();
        Ok(KeyEdit {
            path: path.to_vec(),
            before,
            after: None,
            index: None,
            created_parents: 0,
            element: Some(index),
        })
    }

    /// Reverses an element edit: takes out the element it added (which must
    /// still be there) or puts back the one it removed, where it was.
    fn reverse_element(&self, edit: &KeyEdit, at: usize) -> Result<(), String> {
        let path = &edit.path;
        match (&edit.before, &edit.after) {
            (None, Some(added)) => {
                let array = self.array_at(path).ok_or("the list isn't there")?;
                let elements = array.elements();
                let same = |n: &usize| elements[*n].to_serde_value().as_ref() == Some(added);
                let found = Some(at)
                    .filter(|n| *n < elements.len() && same(n))
                    .or_else(|| (0..elements.len()).rev().find(same))
                    .ok_or_else(|| format!("{} has changed since", path.join(".")))?;
                elements[found].clone().remove();
                if edit.created_parents > 0 && array.elements().is_empty() {
                    let (key, parents) = path.split_last().ok_or("an empty key path")?;
                    let object = self.object_at(parents).ok_or("a parent isn't an object")?;
                    if let Some((_, prop)) = find(&object, key) {
                        prop.remove();
                    }
                    self.remove_empty_parents(parents, edit.created_parents - 1)?;
                }
                Ok(())
            }
            (Some(removed), None) => {
                let (key, parents) = path.split_last().ok_or("an empty key path")?;
                let (object, _) = self.object_at_or_create(parents)?;
                let array = object
                    .array_value_or_create(key)
                    .ok_or_else(|| format!("{key} isn't a list"))?;
                let at = at.min(array.elements().len());
                array.insert(at, input(removed));
                Ok(())
            }
            _ => Err("an element edit adds or removes one element".to_owned()),
        }
    }

    /// Removes up to `count` of the objects on `path`, innermost first, while
    /// they're empty.
    fn remove_empty_parents(&self, path: &[String], count: usize) -> Result<(), String> {
        for depth in 0..count {
            let level = path.len() - depth;
            let Some(object) = self.object_at(&path[..level]) else {
                break;
            };
            if !object.properties().is_empty() {
                break;
            }
            let container = self
                .object_at(&path[..level - 1])
                .ok_or("a parent isn't an object")?;
            if let Some((_, prop)) = find(&container, &path[level - 1]) {
                prop.remove();
            }
        }
        Ok(())
    }

    /// Reverses `edit`, provided the key still holds the value the edit left
    /// it with. Otherwise fails without changing anything.
    pub(crate) fn reverse(&self, edit: &KeyEdit) -> Result<(), String> {
        if let Some(toml) = &self.toml {
            return toml.reverse(edit);
        }
        if let Some(text) = &self.lines {
            return self.reverse_line(text, edit);
        }
        self.plain_path(&edit.path)?;
        self.untouched(edit.before.as_ref())?;
        self.untouched(edit.after.as_ref())?;
        if let Some(at) = edit.element {
            return self.reverse_element(edit, at);
        }
        if self.get(&edit.path) != edit.after {
            return Err(format!("{} has changed since", edit.path.join(".")));
        }
        let (key, parents) = edit.path.split_last().ok_or("an empty key path")?;
        match (&edit.before, &edit.after) {
            (None, _) => {
                let object = self.object_at(parents).ok_or("a parent isn't an object")?;
                if let Some((_, prop)) = find(&object, key) {
                    prop.remove();
                }
                // Remove the parents this edit created, innermost first, while empty.
                self.remove_empty_parents(parents, edit.created_parents)?;
            }
            (Some(before), Some(_)) => {
                let object = self.object_at(parents).ok_or("a parent isn't an object")?;
                let (_, prop) = find(&object, key).ok_or("the key isn't there")?;
                prop.set_value(input(before));
            }
            (Some(before), None) => {
                let (object, _) = self.object_at_or_create(parents)?;
                let at = edit
                    .index
                    .unwrap_or(usize::MAX)
                    .min(object.properties().len());
                object.insert(at, key, input(before));
            }
        }
        Ok(())
    }

    /// The file's text after the edits.
    pub(crate) fn text(&self) -> String {
        if let Some(toml) = &self.toml {
            return toml.text();
        }
        if let Some(text) = &self.lines {
            return text.borrow().clone();
        }
        self.restore.apply(self.root.to_string())
    }

    /// The TOML document, for its entry edits, when `format` is TOML.
    pub(crate) fn toml(&self) -> Option<&TomlDoc> {
        self.toml.as_ref()
    }

    pub(crate) fn format(&self) -> Format {
        self.format
    }

    fn array_at(&self, path: &[String]) -> Option<CstArray> {
        let (key, parents) = path.split_last()?;
        self.object_at(parents)?.array_value(key)
    }

    fn object_at(&self, path: &[String]) -> Option<CstObject> {
        let mut object = self.root.object_value()?;
        for key in path {
            object = object.object_value(key)?;
        }
        Some(object)
    }

    /// The object at `path`, creating missing objects; with how many it made.
    fn object_at_or_create(&self, path: &[String]) -> Result<(CstObject, usize), String> {
        let mut object = self.root.object_value_or_set();
        let mut created = 0;
        for key in path {
            if object.get(key).is_none() {
                created += 1;
            }
            object = object
                .object_value_or_create(key)
                .ok_or_else(|| format!("{key} isn't an object"))?;
        }
        Ok((object, created))
    }
}

/// Checks `text` is valid in `format`, as the Harness reads it.
pub(crate) fn validate(format: Format, text: &str) -> Result<(), String> {
    match format {
        Format::Json => parse::json::<Value>(text).map(drop).map_err(String::from),
        Format::Jsonc => parse::jsonc::<Value>(text)
            .map_err(String::from)
            .and_then(|value| match value {
                Value::Object(_) | Value::Null => Ok(()),
                _ => Err("its top level isn't an object".to_owned()),
            }),
        Format::Toml => crate::toml_doc::validate(text),
        Format::Lines => Ok(()),
    }
}

fn find(object: &CstObject, key: &str) -> Option<(usize, CstObjectProp)> {
    object
        .properties()
        .into_iter()
        .enumerate()
        .find(|(_, prop)| {
            prop.name()
                .and_then(|name| name.decoded_value().ok())
                .is_some_and(|name| name == key)
        })
}

fn input(value: &Value) -> CstInputValue {
    match value {
        Value::Null => CstInputValue::Null,
        Value::Bool(b) => CstInputValue::Bool(*b),
        Value::Number(n) => CstInputValue::Number(n.to_string()),
        Value::String(s) => CstInputValue::String(s.clone()),
        Value::Array(items) => CstInputValue::Array(items.iter().map(input).collect()),
        Value::Object(map) => {
            CstInputValue::Object(map.iter().map(|(k, v)| (k.clone(), input(v))).collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|k| k.to_string()).collect()
    }

    const PRETTY: &str = "{\n  \"model\": \"opus\",\n  \"skillOverrides\": {\n    \"a\": \"off\",\n    \"b\": \"off\"\n  },\n  \"theme\": \"dark\"\n}\n";

    #[test]
    fn removing_a_key_and_reversing_it_puts_back_the_exact_bytes() {
        let doc = ConfigDoc::parse(Format::Json, Some(PRETTY)).unwrap();
        let edit = doc
            .set(&path(&["skillOverrides", "a"]), None)
            .unwrap()
            .unwrap();
        assert!(!doc.text().contains("\"a\""));

        let doc = ConfigDoc::parse(Format::Json, Some(&doc.text())).unwrap();
        doc.reverse(&edit).unwrap();

        assert_eq!(doc.text(), PRETTY);
    }

    #[test]
    fn adding_a_key_with_new_parents_and_reversing_it_puts_back_the_exact_bytes() {
        let original = "{\n  \"model\": \"opus\"\n}\n";
        let doc = ConfigDoc::parse(Format::Json, Some(original)).unwrap();
        let edit = doc
            .set(&path(&["skillOverrides", "zz"]), Some(Value::from("off")))
            .unwrap()
            .unwrap();
        assert_eq!(
            doc.text(),
            "{\n  \"model\": \"opus\",\n  \"skillOverrides\": {\n    \"zz\": \"off\"\n  }\n}\n"
        );

        let doc = ConfigDoc::parse(Format::Json, Some(&doc.text())).unwrap();
        doc.reverse(&edit).unwrap();

        assert_eq!(doc.text(), original);
    }

    #[test]
    fn reversing_refuses_when_the_key_changed_since() {
        let doc = ConfigDoc::parse(Format::Json, Some(PRETTY)).unwrap();
        let edit = doc
            .set(&path(&["skillOverrides", "c"]), Some(Value::from("off")))
            .unwrap()
            .unwrap();
        doc.set(&path(&["skillOverrides", "c"]), Some(Value::from("on")))
            .unwrap();
        let text = doc.text();

        assert!(doc.reverse(&edit).is_err());
        assert_eq!(doc.text(), text);
    }

    #[test]
    fn a_file_that_is_not_json_or_not_an_object_is_refused() {
        assert!(ConfigDoc::parse(Format::Json, Some("{ \"a\": 1, // comment\n}")).is_err());
        assert!(ConfigDoc::parse(Format::Json, Some("[1, 2]")).is_err());
        assert!(ConfigDoc::parse(Format::Json, Some("   ")).is_ok());
        assert!(ConfigDoc::parse(Format::Json, None).is_ok());
    }
}
