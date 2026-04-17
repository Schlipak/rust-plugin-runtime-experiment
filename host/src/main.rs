use std::fmt::{self, Display};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{DateTime, Local, Utc};
use tracing::Subscriber;
use tracing::{Level, debug, error, info, warn};
use tracing_subscriber::fmt::FmtContext;
use tracing_subscriber::fmt::format::{FormatEvent, FormatFields, Writer};
use tracing_subscriber::registry::LookupSpan;
use wasmtime::component::{Component, HasSelf, Linker, ResourceTable, bindgen};
use wasmtime::{Config, Engine, Store};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

bindgen!({
    path: "../plugin-sdk/wit/v1",
    world: "runtime-plugin",
});

use crate::exports::myapp::plugin_sdk::plugin::PluginInfo;
use crate::exports::myapp::plugin_sdk::plugin::Semver;

const ANSI_RESET: &str = "\x1b[0m";
const ANSI_BOLD: &str = "\x1b[1m";
const ANSI_DIM: &str = "\x1b[2m";
const ANSI_RED: &str = "\x1b[31m";
const ANSI_GREEN: &str = "\x1b[32m";
const ANSI_YELLOW: &str = "\x1b[33m";
const ANSI_BLUE: &str = "\x1b[34m";
const ANSI_MAGENTA: &str = "\x1b[35m";
const ANSI_CYAN: &str = "\x1b[36m";
const ANSI_WHITE: &str = "\x1b[37m";

fn initialize_logging() {
    tracing_subscriber::fmt()
        .with_max_level(Level::INFO)
        .with_target(true)
        .with_ansi(true)
        .event_format(LogFormatter)
        .init();
}

struct LogFormatter;

impl<S, N> FormatEvent<S, N> for LogFormatter
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
    N: for<'writer> FormatFields<'writer> + 'static,
{
    fn format_event(
        &self,
        _context: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &tracing::Event<'_>,
    ) -> fmt::Result {
        let metadata = event.metadata();
        let current_time = Local::now().format("%H:%M:%S").to_string();

        let level_style = match *metadata.level() {
            Level::ERROR => ANSI_RED,
            Level::WARN => ANSI_YELLOW,
            Level::INFO => ANSI_GREEN,
            Level::DEBUG => ANSI_BLUE,
            Level::TRACE => ANSI_DIM,
        };

        let prefix_style = match metadata.target() {
            "host" => ANSI_CYAN,
            "runtime" => ANSI_MAGENTA,
            "plugin" => ANSI_YELLOW,
            _ => ANSI_WHITE,
        };

        let normalized_prefix = match metadata.target() {
            "host" => "HOST",
            "runtime" => "RUNTIME",
            "plugin" => "PLUGIN",
            _ => "DEPS",
        };

        write!(
            writer,
            "{ANSI_DIM}{current_time}{ANSI_RESET} {level_style}{:>5}{ANSI_RESET} {prefix_style}{ANSI_BOLD}[{normalized_prefix}]{ANSI_RESET} ",
            metadata.level()
        )?;

        let mut visitor = MessageVisitor::default();
        event.record(&mut visitor);

        if let Some(message) = visitor.message {
            write!(writer, "{message}")?;
        }

        if let Some(plugin_name) = visitor.plugin_name {
            write!(writer, " {ANSI_DIM}({plugin_name}){ANSI_RESET}")?;
        }

        writeln!(writer)
    }
}

#[derive(Default)]
struct MessageVisitor {
    message: Option<String>,
    plugin_name: Option<String>,
}

impl tracing::field::Visit for MessageVisitor {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        match field.name() {
            "message" => {
                self.message = Some(value.to_string());
            }
            "plugin_name" => {
                self.plugin_name = Some(value.to_string());
            }
            _ => {}
        }
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn fmt::Debug) {
        match field.name() {
            "message" if self.message.is_none() => {
                self.message = Some(format!("{value:?}"));
            }
            "plugin_name" if self.plugin_name.is_none() => {
                self.plugin_name = Some(format!("{value:?}").trim_matches('"').to_string());
            }
            _ => {}
        }
    }
}

impl Display for Semver {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.pre, &self.build) {
            (Some(pre_release), Some(build_metadata)) => {
                write!(
                    formatter,
                    "{}.{}.{}-{}+{}",
                    self.major, self.minor, self.patch, pre_release, build_metadata
                )
            }
            (Some(pre_release), None) => {
                write!(
                    formatter,
                    "{}.{}.{}-{}",
                    self.major, self.minor, self.patch, pre_release
                )
            }
            (None, Some(build_metadata)) => {
                write!(
                    formatter,
                    "{}.{}.{}+{}",
                    self.major, self.minor, self.patch, build_metadata
                )
            }
            (None, None) => {
                write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
            }
        }
    }
}

struct HostState {
    wasi_context: WasiCtx,
    resource_table: ResourceTable,
    plugin_info: Option<PluginInfo>,
}

impl HostState {
    fn new() -> Self {
        Self {
            wasi_context: WasiCtxBuilder::new()
                .inherit_stdout()
                .inherit_stderr()
                .build(),
            resource_table: ResourceTable::new(),
            plugin_info: None,
        }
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

impl myapp::plugin_sdk::host::Host for HostState {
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

struct LoadedPlugin {
    path: PathBuf,
    store: Store<HostState>,
    bindings: RuntimePlugin,
    info: PluginInfo,
}

enum PluginCallError {
    PluginError {
        plugin_name: String,
        message: String,
    },
    RuntimeTrap {
        plugin_name: String,
        path: PathBuf,
        error: anyhow::Error,
    },
}

impl Display for PluginCallError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PluginError {
                plugin_name,
                message,
            } => {
                write!(
                    formatter,
                    "Plugin `{plugin_name}` returned an error: {message}"
                )
            }
            Self::RuntimeTrap {
                plugin_name,
                path,
                error,
            } => {
                write!(
                    formatter,
                    "Plugin `{plugin_name}` trapped and will be removed ({}) : {error}",
                    path.display()
                )
            }
        }
    }
}

impl LoadedPlugin {
    fn new(path: PathBuf, engine: &Engine) -> Result<Self> {
        let component = Component::from_file(engine, &path)
            .with_context(|| format!("Failed to load component from `{}`", path.display()))?;

        debug!(target: "runtime", "Component file loaded");

        let mut linker = Linker::new(engine);

        wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
        myapp::plugin_sdk::host::add_to_linker::<_, HasSelf<_>>(&mut linker, |state| state)?;

        debug!(target: "runtime", "Linker configured");

        let mut store = Store::new(engine, HostState::new());
        let bindings = RuntimePlugin::instantiate(&mut store, &component, &linker)
            .with_context(|| format!("Failed to instantiate plugin `{}`", path.display()))?;

        let info = bindings
            .myapp_plugin_sdk_plugin()
            .call_info(&mut store)
            .with_context(|| format!("Failed to read plugin info from `{}`", path.display()))?;

        store.data_mut().plugin_info = Some(info.clone());

        Ok(Self {
            path,
            store,
            bindings,
            info,
        })
    }

    fn run(&mut self, input: &str) -> std::result::Result<String, PluginCallError> {
        debug!(target: "runtime", plugin_name = %self.info.name, "Calling run()");

        match self
            .bindings
            .myapp_plugin_sdk_plugin()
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

    fn on_load(&mut self) -> Result<()> {
        info!(
            target: "runtime",
            plugin_name = %self.info.name,
            "Calling on_load"
        );

        self.bindings
            .myapp_plugin_sdk_plugin()
            .call_on_load(&mut self.store)
            .with_context(|| format!("Plugin `{}` failed during on_load()", self.info.name))?;

        info!(
            target: "runtime",
            plugin_name = %self.info.name,
            "on_load completed"
        );

        Ok(())
    }

    fn on_unload(&mut self) -> Result<()> {
        info!(
            target: "runtime",
            plugin_name = %self.info.name,
            "Calling on_unload"
        );

        self.bindings
            .myapp_plugin_sdk_plugin()
            .call_on_unload(&mut self.store)
            .with_context(|| format!("Plugin `{}` failed during on_unload()", self.info.name))?;

        info!(
            target: "runtime",
            plugin_name = %self.info.name,
            "on_unload completed"
        );

        Ok(())
    }

    fn log_loaded_message(&self) {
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

struct PluginRuntime {
    engine: Engine,
    plugins: Vec<LoadedPlugin>,
}

impl PluginRuntime {
    fn new() -> Result<Self> {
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

    fn load_plugin<P>(&mut self, path: P) -> Result<PluginInfo>
    where
        P: AsRef<Path>,
    {
        info!(target: "runtime", "Loading plugin");

        let mut plugin = LoadedPlugin::new(path.as_ref().to_path_buf(), &self.engine)?;

        plugin.log_loaded_message();
        plugin.on_load()?;

        let plugin_info = plugin.info.clone();
        self.plugins.push(plugin);

        info!(
            target: "runtime",
            plugin_name = %plugin_info.name,
            message = %format!("Plugin registered (v{})", plugin_info.version)
        );

        Ok(plugin_info)
    }

    fn load_plugins_from_directory<P>(&mut self, directory: P) -> Result<Vec<PluginInfo>>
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
            message = %format!("Finished scanning plugin directory ({} loaded)", loaded_plugins.len())
        );

        Ok(loaded_plugins)
    }

    fn unload_plugin_at(&mut self, index: usize) {
        let mut plugin = self.plugins.remove(index);

        info!(
            target: "runtime",
            plugin_name = %plugin.info.name,
            "Unloading plugin"
        );

        if let Err(error) = plugin.on_unload() {
            error!(
                target: "runtime",
                plugin_name = %plugin.info.name,
                message = %format!("Failed to unload plugin cleanly: {error}")
            );
        } else {
            info!(
                target: "runtime",
                plugin_name = %plugin.info.name,
                "Plugin unloaded cleanly"
            );
        }
    }

    fn run_plugin(&mut self, index: usize, input: &str) -> Result<Option<String>> {
        let result = {
            let plugin = &mut self.plugins[index];
            plugin.run(input)
        };

        match result {
            Ok(value) => {
                info!(
                    target: "runtime",
                    plugin_name = %self.plugins[index].info.name,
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

                Err(anyhow::anyhow!(message))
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

    fn run_all_plugins(&mut self, input: &str) -> Vec<Result<String>> {
        info!(
            target: "runtime",
            message = %format!("Running all loaded plugins ({})", self.plugins.len())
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
}

impl Drop for PluginRuntime {
    fn drop(&mut self) {
        info!(
            target: "runtime",
            message = %format!("Shutting down plugin runtime ({})", self.plugins.len())
        );

        while !self.plugins.is_empty() {
            self.unload_plugin_at(self.plugins.len() - 1);
        }

        info!(target: "runtime", "Plugin runtime shutdown complete");
    }
}

fn main() -> Result<()> {
    initialize_logging();

    info!(target: "host", "Starting host application");

    let mut runtime = PluginRuntime::new()?;

    runtime.load_plugin("../plugins/hello/target/wasm32-wasip1/debug/hello_plugin.wasm")?;
    runtime.load_plugin("../plugins/foobar/target/wasm32-wasip1/debug/foobar_plugin.wasm")?;

    for result in runtime.run_all_plugins("hello from host") {
        match result {
            Ok(value) => {
                info!(
                    target: "host",
                    message = %format!("Plugin returned: {value}")
                );
            }
            Err(error) => {
                warn!(
                    target: "host",
                    message = %format!("Plugin returned an error: {error}")
                );
            }
        }
    }

    info!(target: "host", "Host application finished");
    Ok(())
}
