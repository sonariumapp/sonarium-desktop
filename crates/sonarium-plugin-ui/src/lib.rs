//! Declarative UI schema for Sonarium plugins.
//!
//! Plugins never ship React, DOM or CSS. They describe a bounded document made
//! of settings inputs, buttons, status text, lists and simple layout nodes, and
//! each host renders the same document natively: gpui on desktop, Compose on
//! Android. Every action the user takes is sent back to the plugin over JSON-RPC
//! together with the current input values.

use std::collections::{BTreeMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_BODY_NODES: usize = 512;
pub const MAX_DEPTH: usize = 8;
pub const MAX_LIST_ITEMS: usize = 500;
pub const MAX_OPTIONS: usize = 100;
pub const MAX_TEXT_CHARS: usize = 4_000;
pub const MAX_SHORT_TEXT_CHARS: usize = 200;
pub const MAX_ID_CHARS: usize = 80;
pub const MAX_ACTION_CHARS: usize = 80;

/// A complete plugin view or settings screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiDocument {
    /// Schema version. Currently always `1`.
    pub version: u32,
    pub title: Option<String>,
    pub description: Option<String>,
    /// Top-level blocks, rendered vertically.
    #[serde(default)]
    pub body: Vec<UiNode>,
}

/// A renderer-agnostic node. Unknown node types are rejected at parse time so
/// no host can accidentally render a node it does not understand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum UiNode {
    /// Vertical group with an optional heading.
    Section {
        id: Option<String>,
        title: Option<String>,
        description: Option<String>,
        #[serde(default)]
        children: Vec<UiNode>,
    },
    /// Horizontal group. Renderers may wrap children on narrow screens.
    Row {
        id: Option<String>,
        #[serde(default)]
        children: Vec<UiNode>,
    },
    /// Plain text with an optional emphasis role.
    Text {
        text: String,
        #[serde(default)]
        emphasis: TextEmphasis,
    },
    /// A short status line, e.g. "Connected as …" or an error.
    Status {
        id: Option<String>,
        text: String,
        #[serde(default)]
        tone: Tone,
    },
    /// A settings input. Its current value is included in every action event.
    Input {
        id: String,
        label: String,
        #[serde(default)]
        description: Option<String>,
        input: InputKind,
        #[serde(default)]
        value: Option<Value>,
        #[serde(default)]
        placeholder: Option<String>,
        #[serde(default)]
        options: Vec<UiOption>,
        #[serde(default)]
        disabled: bool,
        #[serde(default)]
        error: Option<String>,
    },
    /// A primary/secondary/destructive button that dispatches `action`.
    Button {
        id: Option<String>,
        label: String,
        /// Action name sent back to the plugin, e.g. `account.connect`.
        action: String,
        #[serde(default)]
        kind: ActionKind,
        #[serde(default)]
        disabled: bool,
        #[serde(default)]
        busy: bool,
    },
    /// A list of rows with optional metadata, badge and per-row actions.
    List {
        id: Option<String>,
        #[serde(default)]
        empty_text: Option<String>,
        #[serde(default)]
        items: Vec<UiListItem>,
        #[serde(default)]
        selected: Option<String>,
    },
    Divider,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextEmphasis {
    #[default]
    Body,
    Caption,
    Heading,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    #[default]
    Neutral,
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    Text,
    Password,
    Number,
    Toggle,
    Select,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiOption {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    #[default]
    Secondary,
    Primary,
    Quiet,
    Destructive,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiListItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub meta: Option<String>,
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub tone: Tone,
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub actions: Vec<UiRowAction>,
}

/// An action attached to a list row. It dispatches with `item_id` set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiRowAction {
    #[serde(default)]
    pub id: Option<String>,
    pub label: String,
    pub action: String,
    #[serde(default)]
    pub kind: ActionKind,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub busy: bool,
}

/// The event a host sends to the plugin when the user presses a button, a row
/// action, or selects a row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiActionEvent {
    pub view_id: String,
    #[serde(default)]
    pub node_id: Option<String>,
    #[serde(default)]
    pub item_id: Option<String>,
    pub action: String,
    /// Current values of every input in the view, keyed by input id.
    #[serde(default)]
    pub values: BTreeMap<String, Value>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UiError {
    #[error("unsupported UI schema version {0}; expected {SCHEMA_VERSION}")]
    UnsupportedVersion(u32),
    #[error("UI document has too many nodes ({count}); limit is {MAX_BODY_NODES}")]
    TooManyNodes { count: usize },
    #[error("UI document is nested too deeply; limit is {MAX_DEPTH}")]
    TooDeep,
    #[error("UI list has too many items ({count}); limit is {MAX_LIST_ITEMS}")]
    TooManyItems { count: usize },
    #[error("UI list has too many select options ({count}); limit is {MAX_OPTIONS}")]
    TooManyOptions { count: usize },
    #[error("UI string field `{field}` is too long ({len} chars); limit is {max}")]
    TextTooLong {
        field: &'static str,
        len: usize,
        max: usize,
    },
    #[error("UI string field `{field}` contains control characters")]
    ControlCharacters { field: &'static str },
    #[error("UI text is empty for `{field}`")]
    EmptyText { field: &'static str },
    #[error("UI id `{id}` is invalid; use lowercase letters, digits, `.`, `_` or `-`")]
    InvalidId { id: String },
    #[error("UI action `{action}` is invalid")]
    InvalidAction { action: String },
    #[error("duplicate UI id `{id}`")]
    DuplicateId { id: String },
    #[error("input `{id}` of type `{kind}` has an invalid default value")]
    InvalidDefaultValue { id: String, kind: &'static str },
    #[error(
        "select input `{id}` needs at least one option and cannot contain empty option values"
    )]
    InvalidSelect { id: String },
    #[error("UI document JSON is invalid: {0}")]
    Json(String),
}

impl UiDocument {
    pub fn parse(json: &str) -> Result<Self, UiError> {
        let document: Self =
            serde_json::from_str(json).map_err(|error| UiError::Json(error.to_string()))?;
        document.validate()?;
        Ok(document)
    }

    pub fn from_value(value: Value) -> Result<Self, UiError> {
        let document: Self =
            serde_json::from_value(value).map_err(|error| UiError::Json(error.to_string()))?;
        document.validate()?;
        Ok(document)
    }

    pub fn to_value(&self) -> Result<Value, UiError> {
        self.validate()?;
        serde_json::to_value(self).map_err(|error| UiError::Json(error.to_string()))
    }

    /// Check every limit and invariant hosts rely on before rendering.
    pub fn validate(&self) -> Result<(), UiError> {
        if self.version != SCHEMA_VERSION {
            return Err(UiError::UnsupportedVersion(self.version));
        }
        if let Some(title) = &self.title {
            validate_text("title", title, MAX_SHORT_TEXT_CHARS, true)?;
        }
        if let Some(description) = &self.description {
            validate_text("description", description, MAX_TEXT_CHARS, true)?;
        }

        let mut validator = Validator::default();
        for node in &self.body {
            validator.visit(node, 1, true)?;
        }
        Ok(())
    }

    /// Collect the current values of every input, using defaults where present.
    pub fn input_values(&self) -> BTreeMap<String, Value> {
        let mut values = BTreeMap::new();
        collect_values(&self.body, &mut values);
        values
    }

    /// Return a copy with the value of input `id` replaced. Useful for renderers
    /// that keep edit state inside the document.
    pub fn with_input_value(&self, id: &str, value: Value) -> Option<Self> {
        let mut next = self.clone();
        if set_input_value(&mut next.body, id, &value) {
            Some(next)
        } else {
            None
        }
    }

    /// Find an input by id.
    pub fn input(&self, id: &str) -> Option<&UiNode> {
        find_input(&self.body, id)
    }
}

#[derive(Default)]
struct Validator {
    ids: HashSet<String>,
    node_count: usize,
}

impl Validator {
    fn register_id(&mut self, id: Option<&str>, field: &'static str) -> Result<(), UiError> {
        let Some(id) = id else { return Ok(()) };
        validate_id(id)?;
        if !self.ids.insert(id.to_string()) {
            return Err(UiError::DuplicateId { id: id.to_string() });
        }
        let _ = field;
        Ok(())
    }

    fn visit(&mut self, node: &UiNode, depth: usize, top_level: bool) -> Result<(), UiError> {
        if depth > MAX_DEPTH {
            return Err(UiError::TooDeep);
        }
        self.node_count += 1;
        if self.node_count > MAX_BODY_NODES {
            return Err(UiError::TooManyNodes {
                count: self.node_count,
            });
        }

        match node {
            UiNode::Section {
                id,
                title,
                description,
                children,
            } => {
                self.register_id(id.as_deref(), "section")?;
                validate_optional_text(
                    "section.title",
                    title.as_deref(),
                    MAX_SHORT_TEXT_CHARS,
                    true,
                )?;
                validate_optional_text(
                    "section.description",
                    description.as_deref(),
                    MAX_TEXT_CHARS,
                    true,
                )?;
                for child in children {
                    self.visit(child, depth + 1, false)?;
                }
            }
            UiNode::Row { id, children } => {
                self.register_id(id.as_deref(), "row")?;
                for child in children {
                    self.visit(child, depth + 1, false)?;
                }
            }
            UiNode::Text { text, .. } => {
                if top_level {
                    // Allowed at top level, no extra restriction.
                }
                validate_text("text", text, MAX_TEXT_CHARS, false)?;
            }
            UiNode::Status { id, text, .. } => {
                self.register_id(id.as_deref(), "status")?;
                validate_text("status.text", text, MAX_TEXT_CHARS, false)?;
            }
            UiNode::Input {
                id,
                label,
                description,
                input,
                value,
                placeholder,
                options,
                error,
                ..
            } => {
                validate_id(id)?;
                if !self.ids.insert(id.clone()) {
                    return Err(UiError::DuplicateId { id: id.clone() });
                }
                validate_text("input.label", label, MAX_SHORT_TEXT_CHARS, false)?;
                validate_optional_text(
                    "input.description",
                    description.as_deref(),
                    MAX_TEXT_CHARS,
                    true,
                )?;
                validate_optional_text(
                    "input.placeholder",
                    placeholder.as_deref(),
                    MAX_SHORT_TEXT_CHARS,
                    true,
                )?;
                validate_optional_text(
                    "input.error",
                    error.as_deref(),
                    MAX_SHORT_TEXT_CHARS,
                    true,
                )?;

                if options.len() > MAX_OPTIONS {
                    return Err(UiError::TooManyOptions {
                        count: options.len(),
                    });
                }
                for option in options {
                    validate_text("option.label", &option.label, MAX_SHORT_TEXT_CHARS, false)?;
                    validate_text("option.value", &option.value, MAX_SHORT_TEXT_CHARS, false)?;
                }

                let kind = match input {
                    InputKind::Text | InputKind::Password => "text",
                    InputKind::Number => "number",
                    InputKind::Toggle => "toggle",
                    InputKind::Select => "select",
                };
                match input {
                    InputKind::Select => {
                        if options.is_empty()
                            || options.iter().any(|option| option.value.is_empty())
                        {
                            return Err(UiError::InvalidSelect { id: id.clone() });
                        }
                        let mut seen = HashSet::new();
                        for option in options {
                            if !seen.insert(option.value.as_str()) {
                                return Err(UiError::InvalidSelect { id: id.clone() });
                            }
                        }
                    }
                    _ => {
                        if !options.is_empty() {
                            return Err(UiError::InvalidSelect { id: id.clone() });
                        }
                    }
                }

                if let Some(default) = value {
                    let valid = match input {
                        InputKind::Text | InputKind::Password => default
                            .as_str()
                            .is_some_and(|s| s.chars().count() <= MAX_TEXT_CHARS),
                        InputKind::Number => default.is_number(),
                        InputKind::Toggle => default.is_boolean(),
                        InputKind::Select => default
                            .as_str()
                            .is_some_and(|s| options.iter().any(|option| option.value == s)),
                    };
                    if !valid {
                        return Err(UiError::InvalidDefaultValue {
                            id: id.clone(),
                            kind,
                        });
                    }
                }
            }
            UiNode::Button {
                id, label, action, ..
            } => {
                self.register_id(id.as_deref(), "button")?;
                validate_text("button.label", label, MAX_SHORT_TEXT_CHARS, false)?;
                validate_action(action)?;
            }
            UiNode::List {
                id,
                empty_text,
                items,
                selected,
            } => {
                self.register_id(id.as_deref(), "list")?;
                validate_optional_text(
                    "list.empty_text",
                    empty_text.as_deref(),
                    MAX_TEXT_CHARS,
                    true,
                )?;
                if items.len() > MAX_LIST_ITEMS {
                    return Err(UiError::TooManyItems { count: items.len() });
                }
                let mut item_ids = HashSet::new();
                for item in items {
                    validate_id(&item.id)?;
                    if !item_ids.insert(item.id.as_str()) {
                        return Err(UiError::DuplicateId {
                            id: item.id.clone(),
                        });
                    }
                    validate_text("item.title", &item.title, MAX_SHORT_TEXT_CHARS, false)?;
                    validate_optional_text(
                        "item.subtitle",
                        item.subtitle.as_deref(),
                        MAX_TEXT_CHARS,
                        true,
                    )?;
                    validate_optional_text(
                        "item.meta",
                        item.meta.as_deref(),
                        MAX_SHORT_TEXT_CHARS,
                        true,
                    )?;
                    validate_optional_text(
                        "item.badge",
                        item.badge.as_deref(),
                        MAX_SHORT_TEXT_CHARS,
                        true,
                    )?;
                    for action in &item.actions {
                        validate_optional_text(
                            "item.action.id",
                            action.id.as_deref(),
                            MAX_ID_CHARS,
                            true,
                        )?;
                        validate_text(
                            "item.action.label",
                            &action.label,
                            MAX_SHORT_TEXT_CHARS,
                            false,
                        )?;
                        validate_action(&action.action)?;
                    }
                }
                if let Some(selected) = selected {
                    if !item_ids.contains(selected.as_str()) {
                        return Err(UiError::Json(format!(
                            "selected item `{selected}` is not in the list"
                        )));
                    }
                }
            }
            UiNode::Divider => {}
        }
        Ok(())
    }
}

fn validate_optional_text(
    field: &'static str,
    text: Option<&str>,
    max: usize,
    allow_empty: bool,
) -> Result<(), UiError> {
    if let Some(text) = text {
        validate_text(field, text, max, allow_empty)?;
    }
    Ok(())
}

fn validate_text(
    field: &'static str,
    text: &str,
    max: usize,
    allow_empty: bool,
) -> Result<(), UiError> {
    if !allow_empty && text.trim().is_empty() {
        return Err(UiError::EmptyText { field });
    }
    if text.chars().count() > max {
        return Err(UiError::TextTooLong {
            field,
            len: text.chars().count(),
            max,
        });
    }
    if text
        .chars()
        .any(|character| character.is_control() && character != '\n')
    {
        return Err(UiError::ControlCharacters { field });
    }
    Ok(())
}

fn validate_id(id: &str) -> Result<(), UiError> {
    let valid_len = !id.is_empty() && id.chars().count() <= MAX_ID_CHARS;
    let mut chars = id.chars();
    let valid_first = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let valid_rest =
        chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
    if !(valid_len && valid_first && valid_rest) {
        return Err(UiError::InvalidId { id: id.to_string() });
    }
    Ok(())
}

fn validate_action(action: &str) -> Result<(), UiError> {
    let valid_len = !action.is_empty() && action.chars().count() <= MAX_ACTION_CHARS;
    let mut chars = action.chars();
    let valid_first = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let valid_rest = chars.all(|c| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | ':' | '-')
    });
    if !(valid_len && valid_first && valid_rest) {
        return Err(UiError::InvalidAction {
            action: action.to_string(),
        });
    }
    Ok(())
}

fn collect_values(nodes: &[UiNode], values: &mut BTreeMap<String, Value>) {
    for node in nodes {
        match node {
            UiNode::Section { children, .. } | UiNode::Row { children, .. } => {
                collect_values(children, values);
            }
            UiNode::Input {
                id,
                value,
                input,
                options,
                ..
            } => {
                let value = value.clone().unwrap_or_else(|| match input {
                    InputKind::Toggle => Value::Bool(false),
                    InputKind::Number => Value::from(0),
                    InputKind::Select => options
                        .first()
                        .map(|option| Value::String(option.value.clone()))
                        .unwrap_or(Value::Null),
                    InputKind::Text | InputKind::Password => Value::String(String::new()),
                });
                values.insert(id.clone(), value);
            }
            _ => {}
        }
    }
}

fn set_input_value(nodes: &mut [UiNode], id: &str, value: &Value) -> bool {
    for node in nodes {
        match node {
            UiNode::Section { children, .. } | UiNode::Row { children, .. } => {
                if set_input_value(children, id, value) {
                    return true;
                }
            }
            UiNode::Input {
                id: node_id,
                value: default,
                ..
            } if node_id == id => {
                *default = Some(value.clone());
                return true;
            }
            _ => {}
        }
    }
    false
}

fn find_input<'a>(nodes: &'a [UiNode], id: &str) -> Option<&'a UiNode> {
    for node in nodes {
        match node {
            UiNode::Section { children, .. } | UiNode::Row { children, .. } => {
                if let Some(found) = find_input(children, id) {
                    return Some(found);
                }
            }
            UiNode::Input { id: node_id, .. } if node_id == id => return Some(node),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
          "version": 1,
          "title": "Archive.org",
          "description": "Search the live music archive",
          "body": [
            { "type": "status", "id": "connection", "text": "Connected", "tone": "success" },
            {
              "type": "input",
              "id": "query",
              "label": "Search",
              "input": "text",
              "placeholder": "Artist or album"
            },
            {
              "type": "input",
              "id": "lossless",
              "label": "Lossless only",
              "input": "toggle",
              "value": true
            },
            {
              "type": "input",
              "id": "quality",
              "label": "Quality",
              "input": "select",
              "value": "flac",
              "options": [
                { "label": "FLAC", "value": "flac" },
                { "label": "Any", "value": "any" }
              ]
            },
            {
              "type": "button",
              "id": "search",
              "label": "Search",
              "action": "archive.search",
              "kind": "primary"
            },
            {
              "type": "list",
              "id": "results",
              "empty_text": "No results yet",
              "items": [
                {
                  "id": "gd1977-05-08",
                  "title": "Cornell 5/8/77",
                  "subtitle": "Grateful Dead",
                  "badge": "FLAC",
                  "actions": [
                    { "label": "Play", "action": "play", "kind": "primary" }
                  ]
                }
              ]
            }
          ]
        })
    }

    #[test]
    fn parses_and_validates_a_full_document() {
        let document = UiDocument::from_value(sample()).unwrap();
        assert_eq!(document.title.as_deref(), Some("Archive.org"));
        let values = document.input_values();
        assert_eq!(values["query"], json!(""));
        assert_eq!(values["lossless"], json!(true));
        assert_eq!(values["quality"], json!("flac"));
    }

    #[test]
    fn round_trips_json() {
        let document = UiDocument::from_value(sample()).unwrap();
        let json = serde_json::to_string(&document).unwrap();
        let parsed = UiDocument::parse(&json).unwrap();
        assert_eq!(document, parsed);
    }

    #[test]
    fn rejects_unknown_nodes_and_fields() {
        let unknown_node = json!({
          "version": 1,
          "body": [{ "type": "react_component", "source": "…" }]
        });
        assert!(matches!(
            UiDocument::from_value(unknown_node),
            Err(UiError::Json(_))
        ));

        let unknown_field = json!({
          "version": 1,
          "body": [{ "type": "text", "text": "hi", "onClick": "evil" }]
        });
        assert!(matches!(
            UiDocument::from_value(unknown_field),
            Err(UiError::Json(_))
        ));
    }

    #[test]
    fn rejects_wrong_version() {
        let mut doc = sample();
        doc["version"] = json!(2);
        assert_eq!(
            UiDocument::from_value(doc),
            Err(UiError::UnsupportedVersion(2))
        );
    }

    #[test]
    fn rejects_duplicate_ids() {
        let doc = json!({
          "version": 1,
          "body": [
            { "type": "button", "id": "go", "label": "Go", "action": "go" },
            { "type": "button", "id": "go", "label": "Go again", "action": "go" }
          ]
        });
        assert_eq!(
            UiDocument::from_value(doc),
            Err(UiError::DuplicateId { id: "go".into() })
        );
    }

    #[test]
    fn rejects_invalid_defaults() {
        let doc = json!({
          "version": 1,
          "body": [{
            "type": "input",
            "id": "volume",
            "label": "Volume",
            "input": "number",
            "value": "loud"
          }]
        });
        assert_eq!(
            UiDocument::from_value(doc),
            Err(UiError::InvalidDefaultValue {
                id: "volume".into(),
                kind: "number"
            })
        );
    }

    #[test]
    fn rejects_empty_select_and_bad_option_default() {
        let empty = json!({
          "version": 1,
          "body": [{
            "type": "input",
            "id": "mode",
            "label": "Mode",
            "input": "select"
          }]
        });
        assert_eq!(
            UiDocument::from_value(empty),
            Err(UiError::InvalidSelect { id: "mode".into() })
        );

        let bad = json!({
          "version": 1,
          "body": [{
            "type": "input",
            "id": "mode",
            "label": "Mode",
            "input": "select",
            "value": "missing",
            "options": [{ "label": "A", "value": "a" }]
          }]
        });
        assert_eq!(
            UiDocument::from_value(bad),
            Err(UiError::InvalidDefaultValue {
                id: "mode".into(),
                kind: "select"
            })
        );
    }

    #[test]
    fn rejects_too_deep_and_too_many_nodes() {
        let mut node = json!({ "type": "text", "text": "leaf" });
        for _ in 0..MAX_DEPTH {
            node = json!({ "type": "section", "children": [node] });
        }
        let deep = json!({ "version": 1, "body": [node] });
        assert_eq!(UiDocument::from_value(deep), Err(UiError::TooDeep));

        let mut body = Vec::new();
        for index in 0..=MAX_BODY_NODES {
            body.push(json!({ "type": "divider" }));
            let _ = index;
        }
        let many = json!({ "version": 1, "body": body });
        assert_eq!(
            UiDocument::from_value(many),
            Err(UiError::TooManyNodes {
                count: MAX_BODY_NODES + 1
            })
        );
    }

    #[test]
    fn rejects_control_characters_and_bad_actions() {
        let control = json!({
          "version": 1,
          "body": [{ "type": "text", "text": "bad\u{0007}text" }]
        });
        assert_eq!(
            UiDocument::from_value(control),
            Err(UiError::ControlCharacters { field: "text" })
        );

        let action = json!({
          "version": 1,
          "body": [{ "type": "button", "label": "Go", "action": "javascript:alert(1)" }]
        });
        assert_eq!(
            UiDocument::from_value(action),
            Err(UiError::InvalidAction {
                action: "javascript:alert(1)".into()
            })
        );
    }

    #[test]
    fn replaces_input_values_without_mutating_the_original() {
        let document = UiDocument::from_value(sample()).unwrap();
        let updated = document
            .with_input_value("query", json!("grateful dead"))
            .unwrap();
        assert_eq!(document.input_values()["query"], json!(""));
        assert_eq!(updated.input_values()["query"], json!("grateful dead"));
        assert!(document.with_input_value("missing", json!("x")).is_none());
    }

    #[test]
    fn exposes_a_json_schema() {
        let schema = schemars::schema_for!(UiDocument);
        let value = serde_json::to_value(schema).unwrap();
        assert!(value.to_string().contains("UiDocument"));
        assert!(value.to_string().contains("input"));
    }
}
