use chrono::Local;
use std::fmt::{self};
use tracing::Level;
use tracing::Subscriber;
use tracing_subscriber::fmt::FmtContext;
use tracing_subscriber::fmt::format::{FormatEvent, FormatFields, Writer};
use tracing_subscriber::registry::LookupSpan;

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

pub fn initialize_logging() {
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
