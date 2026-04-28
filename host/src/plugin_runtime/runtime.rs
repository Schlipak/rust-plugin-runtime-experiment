use std::fs;
use std::path::Path;

use anyhow::{Result, anyhow};
use tracing::{debug, error, info, warn};
use wasmtime::{Config, Engine};

use crate::plugin_runtime::{
    bindings::exports::ledscape::plugin_sdk::plugin::PluginInfo, errors::PluginCallError,
    loaded_plugin::LoadedPlugin,
};

pub struct PluginRuntime {
    engine: Engine,
    plugins: Vec<LoadedPlugin>,
}

impl PluginRuntime {
    pub fn new() -> Result<Self> {
        info!(target: "runtime", "Initializing plugin runtime");

        let mut config = Config::new();
        config.wasm_component_model(true);

        let engine = Engine::new(&config)?;

        info!(target: "runtime", "Plugin runtime initialized");

        Ok(Self {
            engine,
            plugins: Vec::new(),
        })
    }

    pub fn load_plugin<P>(&mut self, path: P) -> Result<PluginInfo>
    where
        P: AsRef<Path>,
    {
        let path = path.as_ref();

        info!(
            target: "runtime",
            message = %format!("Loading plugin from {}", path.display())
        );

        let mut plugin = LoadedPlugin::new(path.to_path_buf(), &self.engine)?;

        plugin.log_loaded_message();
        plugin.on_load()?;

        let plugin_info = plugin.info().clone();
        self.plugins.push(plugin);

        info!(
            target: "runtime",
            plugin_name = %plugin_info.name,
            message = %format!("Plugin registered (v{})", plugin_info.version)
        );

        Ok(plugin_info)
    }

    pub fn load_plugins_from_directory<P>(&mut self, directory: P) -> Result<Vec<PluginInfo>>
    where
        P: AsRef<Path>,
    {
        let directory_path = directory.as_ref();

        info!(
            target: "runtime",
            message = %format!("Scanning plugin directory: {}", directory_path.display())
        );

        let mut loaded_plugins = Vec::new();

        for directory_entry in fs::read_dir(directory_path)? {
            let directory_entry = directory_entry?;
            let path = directory_entry.path();

            if !path.is_file() {
                debug!(target: "runtime", "Skipping non-file entry");
                continue;
            }

            if path.extension().and_then(|extension| extension.to_str()) != Some("wasm") {
                debug!(target: "runtime", "Skipping non-Wasm file");
                continue;
            }

            let plugin_info = self.load_plugin(&path)?;
            loaded_plugins.push(plugin_info);
        }

        info!(
            target: "runtime",
            message = %format!(
                "Finished scanning plugin directory ({} loaded)",
                self.loaded_plugins_count()
            )
        );

        Ok(loaded_plugins)
    }

    pub fn run_plugin(&mut self, index: usize, input: &str) -> Result<Option<String>> {
        let result = {
            let plugin = &mut self.plugins[index];
            plugin.run(input)
        };

        match result {
            Ok(value) => {
                info!(
                    target: "runtime",
                    plugin_name = %self.plugins[index].info().name,
                    "Plugin returned successfully"
                );

                Ok(Some(value))
            }
            Err(PluginCallError::PluginError {
                plugin_name,
                message,
            }) => {
                warn!(
                    target: "runtime",
                    plugin_name = %plugin_name,
                    message = %format!("Plugin returned a handled error: {message}")
                );

                Err(anyhow!(message))
            }
            Err(PluginCallError::RuntimeTrap {
                plugin_name,
                path,
                error,
            }) => {
                error!(
                    target: "runtime",
                    plugin_name = %plugin_name,
                    message = %format!(
                        "Plugin crashed and will be removed ({}): {error}",
                        path.display()
                    )
                );

                let _crashed_plugin = self.plugins.remove(index);
                Ok(None)
            }
        }
    }

    pub fn run_all_plugins(&mut self, input: &str) -> Vec<Result<String>> {
        info!(
            target: "runtime",
            message = %format!("Running all loaded plugins ({})", self.loaded_plugins_count())
        );

        let mut results = Vec::new();
        let mut index = 0;

        while index < self.plugins.len() {
            match self.run_plugin(index, input) {
                Ok(Some(value)) => {
                    results.push(Ok(value));
                    index += 1;
                }
                Ok(None) => {}
                Err(error) => {
                    results.push(Err(error));
                    index += 1;
                }
            }
        }

        info!(
            target: "runtime",
            message = %format!("Finished running all plugins ({})", results.len())
        );

        results
    }

    pub fn unload_plugin_at(&mut self, index: usize) {
        let mut plugin = self.plugins.remove(index);

        info!(
            target: "runtime",
            plugin_name = %plugin.info().name,
            "Unloading plugin"
        );

        if let Err(error) = plugin.on_unload() {
            error!(
                target: "runtime",
                plugin_name = %plugin.info().name,
                message = %format!("Failed to unload plugin cleanly: {error}")
            );
        } else {
            info!(
                target: "runtime",
                plugin_name = %plugin.info().name,
                "Plugin unloaded cleanly"
            );
        }
    }

    pub fn loaded_plugins_count(&self) -> usize {
        self.plugins.len()
    }
}

impl Drop for PluginRuntime {
    fn drop(&mut self) {
        info!(
            target: "runtime",
            message = %format!("Shutting down plugin runtime ({})", self.loaded_plugins_count())
        );

        while !self.plugins.is_empty() {
            self.unload_plugin_at(self.plugins.len() - 1);
        }

        info!(target: "runtime", "Plugin runtime shutdown complete");
    }
}
