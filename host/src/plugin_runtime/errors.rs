use std::{
    fmt::{self, Display},
    path::PathBuf,
};

pub enum PluginCallError {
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
