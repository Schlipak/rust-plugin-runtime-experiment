use std::path::PathBuf;

use anyhow::{Context, Result};
use chrono::{DateTime, Local, Utc};
use tracing::{debug, error, info, warn};
use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Engine, Store};

use crate::plugin_runtime::bindings::{LedscapePlugin, ledscape};
use crate::plugin_runtime::errors::PluginCallError;
use crate::plugin_runtime::{
    bindings::exports::ledscape::plugin_sdk::plugin::PluginInfo, host_state::HostState,
};

pub struct LoadedPlugin {
    path: PathBuf,
    store: Store<HostState>,
    bindings: LedscapePlugin,
    info: PluginInfo,
}

impl LoadedPlugin {
    pub fn new(path: PathBuf, engine: &Engine) -> Result<Self> {
        let component = Component::from_file(engine, &path)
            .with_context(|| format!("Failed to load component from `{}`", path.display()))?;

        debug!(target: "runtime", "Component file loaded");

        let mut linker = Linker::new(engine);

        wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
        ledscape::plugin_sdk::host::add_to_linker::<_, HasSelf<_>>(&mut linker, |state| state)?;

        debug!(target: "runtime", "Linker configured");

        let mut store = Store::new(engine, HostState::new());
        let bindings = LedscapePlugin::instantiate(&mut store, &component, &linker)
            .with_context(|| format!("Failed to instantiate plugin `{}`", path.display()))?;

        let info = bindings
            .ledscape_plugin_sdk_plugin()
            .call_info(&mut store)
            .with_context(|| format!("Failed to read plugin info from `{}`", path.display()))?;

        store.data_mut().set_plugin_info(info.clone());

        Ok(Self {
            path,
            store,
            bindings,
            info,
        })
    }

    pub fn info(&self) -> &PluginInfo {
        &self.info
    }

    pub fn run(&mut self, input: &str) -> std::result::Result<String, PluginCallError> {
        debug!(target: "runtime", plugin_name = %self.info.name, "Calling run()");

        match self
            .bindings
            .ledscape_plugin_sdk_plugin()
            .call_run(&mut self.store, input)
        {
            Ok(Ok(value)) => {
                info!(
                    target: "runtime",
                    plugin_name = %self.info.name,
                    "run() completed"
                );

                Ok(value)
            }

            Ok(Err(message)) => {
                warn!(
                    target: "runtime",
                    plugin_name = %self.info.name,
                    message = %format!("run() returned an application error: {message}")
                );

                Err(PluginCallError::PluginError {
                    plugin_name: self.info.name.clone(),
                    message,
                })
            }

            Err(error) => {
                error!(
                    target: "runtime",
                    plugin_name = %self.info.name,
                    message = "Plugin trapped during run()"
                );

                Err(PluginCallError::RuntimeTrap {
                    plugin_name: self.info.name.clone(),
                    path: self.path.clone(),
                    error: error.context(format!(
                        "Trap while executing run() for plugin `{}`",
                        self.info.name
                    )),
                })
            }
        }
    }

    pub fn on_load(&mut self) -> Result<()> {
        info!(
            target: "runtime",
            plugin_name = %self.info.name,
            "Calling on_load"
        );

        self.bindings
            .ledscape_plugin_sdk_plugin()
            .call_on_load(&mut self.store)
            .with_context(|| format!("Plugin `{}` failed during on_load()", self.info.name))?;

        info!(
            target: "runtime",
            plugin_name = %self.info.name,
            "on_load completed"
        );

        Ok(())
    }

    pub fn on_unload(&mut self) -> Result<()> {
        info!(
            target: "runtime",
            plugin_name = %self.info.name,
            "Calling on_unload"
        );

        self.bindings
            .ledscape_plugin_sdk_plugin()
            .call_on_unload(&mut self.store)
            .with_context(|| format!("Plugin `{}` failed during on_unload()", self.info.name))?;

        info!(
            target: "runtime",
            plugin_name = %self.info.name,
            "on_unload completed"
        );

        Ok(())
    }

    pub fn log_loaded_message(&self) {
        if let Some(build_time) = self.info.build_time {
            let build_datetime_utc =
                DateTime::<Utc>::from_timestamp(build_time as i64, 0).expect("invalid timestamp");

            let build_datetime_local: DateTime<Local> = build_datetime_utc.with_timezone(&Local);

            info!(
                target: "runtime",
                plugin_name = %self.info.name,
                message = %format!(
                    "Loaded plugin v{} @ {}",
                    self.info.version,
                    build_datetime_local.format("%Y-%m-%d %H:%M:%S")
                )
            );
        } else {
            info!(
                target: "runtime",
                plugin_name = %self.info.name,
                message = %format!("Loaded plugin v{}", self.info.version)
            );
        }
    }
}
