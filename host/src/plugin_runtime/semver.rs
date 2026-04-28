use std::fmt::{self, Display};

use crate::plugin_runtime::bindings::exports::ledscape::plugin_sdk::plugin::Semver;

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
