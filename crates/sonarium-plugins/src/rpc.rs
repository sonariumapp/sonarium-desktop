//! Headless JSON-RPC community plugin runtime.
//!
//! Third-party plugins run inside QuickJS without DOM, React, Node or network
//! access. The host sends JSON-RPC 2.0 requests to the plugin's `sonarium.handle`
//! function. Results are declarative UI documents or plain metadata; all I/O
//! stays in the host behind the plugin's capability grants.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sonarium_plugin_ui::UiDocument;
use thiserror::Error;

use crate::manifest::{ManifestError, PluginManifest, PluginResource};

pub const JSONRPC_VERSION: &str = "2.0";
pub const ERR_PARSE: i64 = -32700;
pub const ERR_INVALID_REQUEST: i64 = -32600;
pub const ERR_METHOD_NOT_FOUND: i64 = -32601;
pub const ERR_INVALID_PARAMS: i64 = -32602;
pub const ERR_INTERNAL: i64 = -32603;

const MAX_RESPONSE_BYTES: usize = 256 * 1024;
const MAX_SOURCE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcRequest {
    pub jsonrpc: String,
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

impl RpcRequest {
    pub fn new(id: impl Into<Value>, method: impl Into<String>, params: Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id: id.into(),
            method: method.into(),
            params,
        }
    }

    pub fn validate(&self) -> Result<(), RpcErrorObject> {
        if self.jsonrpc != JSONRPC_VERSION {
            return Err(RpcErrorObject::new(
                ERR_INVALID_REQUEST,
                "jsonrpc must be \"2.0\"",
            ));
        }
        if self.method.trim().is_empty() {
            return Err(RpcErrorObject::new(
                ERR_INVALID_REQUEST,
                "method is required",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcErrorObject {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcErrorObject {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcResponse {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcErrorObject>,
}

impl RpcResponse {
    pub fn success(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn failure(id: Value, error: RpcErrorObject) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id,
            result: None,
            error: Some(error),
        }
    }

    pub fn is_ok(&self) -> bool {
        self.error.is_none() && self.result.is_some()
    }

    pub fn into_result(self) -> Result<Value, RpcErrorObject> {
        if let Some(error) = self.error {
            return Err(error);
        }
        Ok(self.result.unwrap_or(Value::Null))
    }
}

#[derive(Debug, Error)]
pub enum PluginRuntimeError {
    #[error(transparent)]
    Manifest(#[from] ManifestError),
    #[error("plugin source is too large ({size} bytes; limit is {MAX_SOURCE_BYTES})")]
    SourceTooLarge { size: usize },
    #[error("plugin source does not compile: {0}")]
    Compile(String),
    #[error("plugin runtime failed: {0}")]
    Runtime(String),
    #[error("plugin response is invalid: {0}")]
    Response(String),
}

/// A community plugin loaded in a private QuickJS runtime.
pub struct QuickJsPlugin {
    manifest: PluginManifest,
    runtime: rquickjs::Runtime,
    context: rquickjs::Context,
    next_id: u64,
}

impl QuickJsPlugin {
    pub fn load(manifest: PluginManifest, source: &str) -> Result<Self, PluginRuntimeError> {
        manifest.validate()?;
        if source.len() > MAX_SOURCE_BYTES {
            return Err(PluginRuntimeError::SourceTooLarge { size: source.len() });
        }
        let runtime = rquickjs::Runtime::new()
            .map_err(|error| PluginRuntimeError::Runtime(error.to_string()))?;
        let context = rquickjs::Context::full(&runtime)
            .map_err(|error| PluginRuntimeError::Runtime(error.to_string()))?;
        context.with(|ctx| {
            ctx.eval::<(), _>(source)
                .map_err(|error| PluginRuntimeError::Compile(format_js_error(&ctx, error)))
        })?;
        Ok(Self {
            manifest,
            runtime,
            context,
            next_id: 1,
        })
    }

    pub fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    /// True when the plugin declared permission for `resource`.
    pub fn allows_resource(&self, resource: PluginResource) -> bool {
        self.manifest.permissions().allows_resource(resource)
    }

    pub fn next_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Dispatch a JSON-RPC request to `globalThis.sonarium.handle(request)`.
    pub fn request(&self, request: &RpcRequest) -> RpcResponse {
        if let Err(error) = request.validate() {
            return RpcResponse::failure(request.id.clone(), error);
        }
        let request_json = match serde_json::to_string(request) {
            Ok(json) => json,
            Err(error) => {
                return RpcResponse::failure(
                    request.id.clone(),
                    RpcErrorObject::new(ERR_PARSE, error.to_string()),
                )
            }
        };
        let script = format!(
            r#"JSON.stringify((() => {{
                const __req = {request_json};
                const __api = globalThis.sonarium;
                if (!__api || typeof __api.handle !== 'function') {{
                    return {{ jsonrpc: '2.0', id: __req.id, error: {{ code: {ERR_METHOD_NOT_FOUND}, message: 'plugin does not export sonarium.handle' }} }};
                }}
                try {{
                    const __res = __api.handle(__req);
                    if (__res && typeof __res === 'object' && __res.jsonrpc === '2.0') {{
                        return __res;
                    }}
                    return {{ jsonrpc: '2.0', id: __req.id, result: __res === undefined ? null : __res }};
                }} catch (__err) {{
                    return {{ jsonrpc: '2.0', id: __req.id, error: {{ code: {ERR_INTERNAL}, message: String(__err && __err.message || __err) }} }};
                }}
            }})())"#
        );
        let response_json: Result<String, _> = self.context.with(|ctx| ctx.eval(script.as_str()));
        let response_json = match response_json {
            Ok(json) => json,
            Err(error) => {
                let message = self.context.with(|ctx| format_js_error(&ctx, error));
                return RpcResponse::failure(
                    request.id.clone(),
                    RpcErrorObject::new(ERR_INTERNAL, message),
                );
            }
        };
        if response_json.len() > MAX_RESPONSE_BYTES {
            return RpcResponse::failure(
                request.id.clone(),
                RpcErrorObject::new(ERR_INTERNAL, "plugin response is too large"),
            );
        }
        match serde_json::from_str::<RpcResponse>(&response_json) {
            Ok(response) if response.jsonrpc == JSONRPC_VERSION => response,
            Ok(_) => RpcResponse::failure(
                request.id.clone(),
                RpcErrorObject::new(
                    ERR_INVALID_REQUEST,
                    "plugin returned a non-JSON-RPC response",
                ),
            ),
            Err(error) => RpcResponse::failure(
                request.id.clone(),
                RpcErrorObject::new(ERR_INTERNAL, format!("invalid plugin response: {error}")),
            ),
        }
    }

    /// Send a request with an auto-incremented id.
    pub fn call(&mut self, method: &str, params: Value) -> RpcResponse {
        let id = self.next_id();
        self.request(&RpcRequest::new(id, method, params))
    }

    /// Render a plugin view. The plugin answers `ui.render` with a declarative
    /// [`UiDocument`] which is validated before any host displays it.
    pub fn render(&mut self, view_id: &str, values: Value) -> Result<UiDocument, RpcErrorObject> {
        let response = self.call("ui.render", json!({ "view_id": view_id, "values": values }));
        let result = response.into_result()?;
        UiDocument::from_value(result)
            .map_err(|error| RpcErrorObject::new(ERR_INVALID_PARAMS, error.to_string()))
    }

    /// Send a UI action back to the plugin and validate the returned document
    /// if present.
    pub fn dispatch_ui_action(
        &mut self,
        event: &sonarium_plugin_ui::UiActionEvent,
    ) -> Result<Option<UiDocument>, RpcErrorObject> {
        let params = serde_json::to_value(event)
            .map_err(|error| RpcErrorObject::new(ERR_INVALID_PARAMS, error.to_string()))?;
        let response = self.call("ui.action", params);
        let result = response.into_result()?;
        let document = result.get("document").cloned();
        match document {
            Some(Value::Null) | None => Ok(None),
            Some(value) => UiDocument::from_value(value)
                .map(Some)
                .map_err(|error| RpcErrorObject::new(ERR_INVALID_PARAMS, error.to_string())),
        }
    }

    /// Keep the runtime alive while the plugin is loaded.
    pub fn runtime(&self) -> &rquickjs::Runtime {
        &self.runtime
    }
}

fn format_js_error(ctx: &rquickjs::Ctx<'_>, error: rquickjs::Error) -> String {
    let _ = ctx;
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonarium_plugin_ui::UiActionEvent;
    use std::collections::BTreeMap;

    fn manifest() -> PluginManifest {
        PluginManifest::parse(
            r#"{
              "name": "archive-search",
              "version": "1.0.0",
              "description": "Declarative community archive search",
              "author": "community",
              "main": "index.js",
              "sonarium": {
                "displayName": "Archive Search",
                "category": "metadata",
                "permissions": ["network:archive.org"]
              }
            }"#,
        )
        .unwrap()
    }

    const SAMPLE_PLUGIN: &str = include_str!("../examples/archive_search.js");

    #[test]
    fn evaluates_a_headless_plugin_and_returns_a_declarative_view() {
        let mut plugin = QuickJsPlugin::load(manifest(), SAMPLE_PLUGIN).unwrap();
        assert!(plugin.allows_resource(PluginResource::Storage) == false);
        let document = plugin.render("settings", json!({})).unwrap();
        assert_eq!(document.title.as_deref(), Some("Community Archive Search"));
        document.validate().unwrap();
        assert_eq!(document.input_values()["query"], json!(""));
        assert!(document
            .to_value()
            .unwrap()
            .to_string()
            .contains("archive.search"));
    }

    #[test]
    fn dispatches_actions_through_json_rpc() {
        let mut plugin = QuickJsPlugin::load(manifest(), SAMPLE_PLUGIN).unwrap();
        let mut values = BTreeMap::new();
        values.insert("query".to_string(), json!("Sun Ra"));
        let event = UiActionEvent {
            view_id: "settings".into(),
            node_id: Some("search".into()),
            item_id: None,
            action: "archive.search".into(),
            values,
        };
        let document = plugin.dispatch_ui_action(&event).unwrap().unwrap();
        let status = document
            .body
            .iter()
            .find_map(|node| match node {
                sonarium_plugin_ui::UiNode::Status { text, .. } => Some(text.clone()),
                _ => None,
            })
            .unwrap();
        assert!(status.contains("Sun Ra"), "{status}");
    }

    #[test]
    fn reports_plugin_exceptions_as_json_rpc_errors() {
        let source = r#"
            globalThis.sonarium = {
              handle(request) {
                if (request.method === "boom") throw new Error("kaboom");
                return { ok: true };
              }
            };
        "#;
        let mut plugin = QuickJsPlugin::load(manifest(), source).unwrap();
        let response = plugin.call("boom", json!({}));
        let error = response.clone().into_result().unwrap_err();
        assert_eq!(error.code, ERR_INTERNAL);
        assert!(error.message.contains("kaboom"));
        // A normal result is wrapped in a JSON-RPC envelope with the same id.
        let response = plugin.call("anything", json!({"x": 1}));
        assert!(response.is_ok());
        assert_eq!(response.into_result().unwrap(), json!({"ok": true}));
    }

    #[test]
    fn rejects_plugins_without_bootstrap_or_with_invalid_ui() {
        let mut missing = QuickJsPlugin::load(manifest(), "const x = 1;").unwrap();
        let error = missing
            .call("ui.render", json!({}))
            .into_result()
            .unwrap_err();
        assert_eq!(error.code, ERR_METHOD_NOT_FOUND);

        let bad_ui = r#"
            globalThis.sonarium = {
              handle(request) {
                return { version: 1, body: [{ type: "react", component: "Evil" }] };
              }
            };
        "#;
        let mut plugin = QuickJsPlugin::load(manifest(), bad_ui).unwrap();
        let error = plugin.render("settings", json!({})).unwrap_err();
        assert_eq!(error.code, ERR_INVALID_PARAMS);

        let compile = QuickJsPlugin::load(manifest(), "function ( {")
            .err()
            .unwrap();
        assert!(matches!(compile, PluginRuntimeError::Compile(_)));
    }

    #[test]
    fn enforces_request_validation_and_response_size() {
        let plugin = QuickJsPlugin::load(manifest(), SAMPLE_PLUGIN).unwrap();
        let mut request = RpcRequest::new(7, "ui.render", json!({}));
        request.jsonrpc = "1.0".into();
        let error = plugin.request(&request).into_result().unwrap_err();
        assert_eq!(error.code, ERR_INVALID_REQUEST);

        let huge = r#"
            globalThis.sonarium = {
              handle() { return { payload: "x".repeat(300000) }; }
            };
        "#;
        let mut plugin = QuickJsPlugin::load(manifest(), huge).unwrap();
        let error = plugin
            .call("anything", json!({}))
            .into_result()
            .unwrap_err();
        assert!(error.message.contains("too large"));
    }

    #[test]
    fn rejects_oversized_source() {
        let source = " ".repeat(MAX_SOURCE_BYTES + 1);
        let error = QuickJsPlugin::load(manifest(), &source).err().unwrap();
        assert!(matches!(error, PluginRuntimeError::SourceTooLarge { .. }));
    }
}
