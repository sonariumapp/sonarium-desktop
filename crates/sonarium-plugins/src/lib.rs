//! Sonarium plugin system.
//!
//! * Core plugins are native Rust modules ([`native`]).
//! * Community plugins run headless in QuickJS over JSON-RPC ([`rpc`]).
//! * Every plugin declares capabilities parsed from its manifest ([`manifest`]).
//! * UI is always declarative JSON validated by `sonarium-plugin-ui`.

pub mod manifest;
pub mod monochrome;
pub mod native;
pub mod registry_sign;
pub mod rpc;

pub use registry_sign::verify_registry_signature;

pub use manifest::{
    ManifestError, NetworkScope, SonariumManifest, PermissionSet, PluginCategory, PluginIcon,
    PluginManifest, PluginResource,
};
pub use native::{
    core_plugins, set_archive_results, NativePlugin, NativePluginInfo, PluginEffect, PluginError,
    PluginUpdate,
};
pub use rpc::{
    PluginRuntimeError, QuickJsPlugin, RpcErrorObject, RpcRequest, RpcResponse, ERR_INTERNAL,
    ERR_INVALID_PARAMS, ERR_INVALID_REQUEST, ERR_METHOD_NOT_FOUND, ERR_PARSE, JSONRPC_VERSION,
};
