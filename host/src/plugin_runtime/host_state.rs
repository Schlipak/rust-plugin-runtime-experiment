use tracing::{debug, info};
use wasmtime_wasi::{ResourceTable, WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

use crate::plugin_runtime::bindings::{exports::ledscape::plugin_sdk::plugin::PluginInfo, ledscape};

pub struct HostState {
    wasi_context: WasiCtx,
    resource_table: ResourceTable,
    plugin_info: Option<PluginInfo>,
}

impl HostState {
    pub fn new() -> Self {
        Self {
            wasi_context: WasiCtxBuilder::new()
                .inherit_stdout()
                .inherit_stderr()
                .build(),
            resource_table: ResourceTable::new(),
            plugin_info: None,
        }
    }

    pub fn set_plugin_info(&mut self, plugin_info: impl Into<Option<PluginInfo>>) {
        self.plugin_info = plugin_info.into();
    }
}

impl WasiView for HostState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi_context,
            table: &mut self.resource_table,
        }
    }
}

impl ledscape::plugin_sdk::host::Host for HostState {
    fn log(&mut self, message: String) {
        let plugin_name = self
            .plugin_info
            .as_ref()
            .map(|plugin_info| plugin_info.name.as_str())
            .unwrap_or("(unknown plugin)");

        info!(
            target: "plugin",
            plugin_name = plugin_name,
            message = %message,
        );
    }

    fn get_number(&mut self) -> i32 {
        debug!(target: "host", "Providing number to plugin");
        42
    }
}
