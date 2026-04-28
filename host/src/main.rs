mod logging;
mod plugin_runtime;

use anyhow::Result;
use tracing::{info, warn};

use crate::plugin_runtime::PluginRuntime;

fn main() -> Result<()> {
    logging::initialize_logging();

    info!(target: "host", "Starting host application");

    let mut runtime = PluginRuntime::new()?;

    // runtime.load_plugin("../plugins/hello/target/wasm32-wasip1/debug/hello_plugin.wasm")?;
    // runtime.load_plugin("../plugins/foobar/target/wasm32-wasip1/debug/foobar_plugin.wasm")?;

    runtime.load_plugins_from_directory("plugins")?;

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
