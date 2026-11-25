//! Format-preserving edits to a Harness's config file.
//!
//! An edit changes one key and nothing else: comments, key order, indentation
//! and every other byte stay as they were. Files are never parsed and
//! reserialised. JSON (Claude Code) is edited through a concrete syntax tree;
//! TOML (Codex) through `toml_edit`'s document model, in [`TomlDoc`], which
//! [`ConfigDoc`] forwards to. JSONC (OpenCode) joins [`Format`] when its
//! writes land.
//!
//! Each edit is recorded as a [`KeyEdit`]: the key's path, its value before
//! and after, and enough about where it sat to put it back exactly, so Undo
//! can reverse one change even after later changes to the same file.

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstObject, CstObjectProp, CstRootNode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::toml_doc::TomlDoc;

/// A config file's syntax.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    /// Strict JSON, such as Claude Code's `settings.json`.
    Json,
    /// TOML, such as Codex's `config.toml`, edited by [`TomlDoc`].
    Toml,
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
    /// it removes them again.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(crate) created_parents: usize,
    /// True when this edit adds or removes one entry of an array of tables
    /// (TOML's `[[...]]`): `path` names the array, `before` / `after` hold
    /// the entry, and `index` says where it sat.
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) element: bool,
}

impl KeyEdit {
    pub(crate) fn new(path: Vec<String>, before: Option<Value>, after: Option<Value>) -> KeyEdit {
        KeyEdit {
            path,
            before,
            after,
            index: None,
            created_parents: 0,
            element: false,
        }
    }
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// A parsed config file, ready for format-preserving edits.
pub(crate) struct ConfigDoc {
    format: Format,
    root: CstRootNode,
    /// The document when `format` is TOML; every method forwards to it.
    toml: Option<TomlDoc>,
}

impl ConfigDoc {
    /// Parses `text` (the file's contents; `None` when it doesn't exist yet,
    /// which reads as an empty object). Fails when it isn't valid in
    /// `format` or its top level isn't an object.
    pub(crate) fn parse(format: Format, text: Option<&str>) -> Result<ConfigDoc, String> {
        if format == Format::Toml {
            return Ok(ConfigDoc {
                format,
                root: CstRootNode::parse("", &ParseOptions::default())
                    .map_err(|e| e.to_string())?,
                toml: Some(TomlDoc::parse(text)?),
            });
        }
        let text = text.unwrap_or("");
        if !text.trim().is_empty() {
            validate(format, text)?;
        }
        let root = CstRootNode::parse(text, &ParseOptions::default()).map_err(|e| e.to_string())?;
        if root.value().is_some() && root.object_value().is_none() {
            return Err("its top level isn't an object".to_owned());
        }
        Ok(ConfigDoc {
            format,
            root,
            toml: None,
        })
    }

    /// The value at `path`, if every key on the way exists.
    pub(crate) fn get(&self, path: &[String]) -> Option<Value> {
        if let Some(toml) = &self.toml {
            return toml.get(path);
        }
        let (key, parents) = path.split_last()?;
        let object = self.object_at(parents)?;
        object.get(key)?.value()?.to_serde_value()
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
        let before = self.get(path);
        if before == value {
            return Ok(None);
        }
        let (key, parents) = path.split_last().ok_or("an empty key path")?;
        let mut edit = KeyEdit::new(path.to_vec(), before, value.clone());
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

    /// Reverses `edit`, provided the key still holds the value the edit left
    /// it with. Otherwise fails without changing anything.
    pub(crate) fn reverse(&self, edit: &KeyEdit) -> Result<(), String> {
        if let Some(toml) = &self.toml {
            return toml.reverse(edit);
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
                for depth in 0..edit.created_parents {
                    let level = parents.len() - depth;
                    let Some(object) = self.object_at(&parents[..level]) else {
                        break;
                    };
                    if !object.properties().is_empty() {
                        break;
                    }
                    let container = self
                        .object_at(&parents[..level - 1])
                        .ok_or("a parent isn't an object")?;
                    if let Some((_, prop)) = find(&container, &parents[level - 1]) {
                        prop.remove();
                    }
                }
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
        self.root.to_string()
    }

    pub(crate) fn format(&self) -> Format {
        self.format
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
        Format::Json => serde_json::from_str::<Value>(text)
            .map(drop)
            .map_err(|e| e.to_string()),
        Format::Toml => crate::toml_doc::validate(text),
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
