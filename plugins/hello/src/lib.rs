#[allow(warnings)]
mod bindings;

use bindings::exports::ledscape::plugin_sdk::plugin::Guest;
use bindings::exports::ledscape::plugin_sdk::plugin::PluginInfo;
use bindings::exports::ledscape::plugin_sdk::plugin::Semver;
use bindings::ledscape::plugin_sdk::host;

impl Semver {
    pub fn new(major: u16, minor: u16, patch: u16) -> Self {
        Self {
            major,
            minor,
            patch,
            pre: None,
            build: None,
        }
    }

    pub fn with_pre(mut self, pre: impl Into<String>) -> Self {
        self.pre = Some(pre.into());
        self
    }

    pub fn with_build(mut self, build: impl Into<String>) -> Self {
        self.build = Some(build.into());
        self
    }
}

struct HelloPlugin;

impl Guest for HelloPlugin {
    fn on_load() {
        host::log("Hello, world!");
    }

    fn on_unload() {
        host::log("Goodbye, world!");
    }

    fn info() -> PluginInfo {
        let build_time: u64 = env!("BUILD_TIMESTAMP")
            .parse()
            .expect("BUILD_TIMESTAMP should be a valid u64");

        PluginInfo {
            name: "hello".to_string(),
            version: Semver::new(0, 1, 0).with_pre("beta.1"),
            build_time: Some(build_time),
        }
    }

    fn run(input: String) -> Result<String, String> {
        host::log(&format!("Plugin received: {input}"));
        host::log("Another log line from the plugin!");

        let number: i32 = host::get_number();

        host::log(&format!("Got number `{}` from host", number));

        // panic!("Intentional crash");

        Ok(format!("Hello from plugin: {input}"))
    }
}

bindings::export!(HelloPlugin with_types_in bindings);
