// SPDX-FileCopyrightText: © 2026 Julian Andrews
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Level-filtered logging to stderr.

use std::sync::atomic::{AtomicU8, Ordering};

/// Severity of a log record. Ordered from most to least important.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Level {
    Error = 1,
    Warn = 2,
    Info = 3,
    Debug = 4,
    Trace = 5,
}

/// The most severe level that is still written. `OFF` writes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Filter(Option<Level>);

impl Filter {
    pub(crate) const OFF: Filter = Filter(None);
    pub(crate) const ERROR: Filter = Filter(Some(Level::Error));
    pub(crate) const WARN: Filter = Filter(Some(Level::Warn));
    pub(crate) const INFO: Filter = Filter(Some(Level::Info));
    pub(crate) const DEBUG: Filter = Filter(Some(Level::Debug));
    pub(crate) const TRACE: Filter = Filter(Some(Level::Trace));

    /// Parses a level name (`off`, `error`, `warn`, `info`, `debug`, `trace`),
    /// ignoring case and surrounding whitespace. `None` for an unknown name.
    pub(crate) fn parse(spec: &str) -> Option<Filter> {
        match spec.trim().to_ascii_lowercase().as_str() {
            "off" => Some(Filter::OFF),
            "error" => Some(Filter::ERROR),
            "warn" => Some(Filter::WARN),
            "info" => Some(Filter::INFO),
            "debug" => Some(Filter::DEBUG),
            "trace" => Some(Filter::TRACE),
            _ => None,
        }
    }

    pub(crate) fn allows(self, level: Level) -> bool {
        match self.0 {
            Some(max) => level <= max,
            None => false,
        }
    }
}

impl Level {
    fn name(self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warn => "warn",
            Level::Info => "info",
            Level::Debug => "debug",
            Level::Trace => "trace",
        }
    }
}

/// The process-wide filter. Zero is `OFF`, otherwise the numeric `Level`.
static FILTER: AtomicU8 = AtomicU8::new(0);

/// Applies the CLI filter, else `TAILRACE_LOG`, else `info`.
pub(crate) fn init(cli: Option<Filter>) {
    let filter = match cli {
        Some(filter) => filter,
        None => match std::env::var("TAILRACE_LOG") {
            Ok(spec) if !spec.trim().is_empty() => Filter::parse(&spec).unwrap_or_else(|| {
                // Before `init` there is no logger to use.
                eprintln!("tailrace: warn: unknown TAILRACE_LOG={spec:?}, using info");
                Filter::INFO
            }),
            _ => Filter::INFO,
        },
    };
    FILTER.store(filter.bits(), Ordering::Relaxed);
}

pub(crate) fn enabled(level: Level) -> bool {
    Filter::from_bits(FILTER.load(Ordering::Relaxed)).allows(level)
}

/// Writes one record. Errors are dropped: a closed stderr must not take the
/// window manager down.
pub(crate) fn write(level: Level, args: std::fmt::Arguments<'_>) {
    let _ = write_record(&mut std::io::stderr().lock(), level, args);
}

pub(crate) fn write_record(
    out: &mut impl std::io::Write,
    level: Level,
    args: std::fmt::Arguments<'_>,
) -> std::io::Result<()> {
    writeln!(out, "tailrace: {}: {args}", level.name())
}

impl Filter {
    fn bits(self) -> u8 {
        self.0.map_or(0, |level| level as u8)
    }

    fn from_bits(bits: u8) -> Filter {
        Filter(match bits {
            1 => Some(Level::Error),
            2 => Some(Level::Warn),
            3 => Some(Level::Info),
            4 => Some(Level::Debug),
            5 => Some(Level::Trace),
            _ => None,
        })
    }
}

#[macro_export]
macro_rules! error {
    ($($arg:tt)*) => {
        if $crate::log::enabled($crate::log::Level::Error) {
            $crate::log::write($crate::log::Level::Error, ::std::format_args!($($arg)*));
        }
    };
}

#[macro_export]
macro_rules! warn {
    ($($arg:tt)*) => {
        if $crate::log::enabled($crate::log::Level::Warn) {
            $crate::log::write($crate::log::Level::Warn, ::std::format_args!($($arg)*));
        }
    };
}

#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => {
        if $crate::log::enabled($crate::log::Level::Info) {
            $crate::log::write($crate::log::Level::Info, ::std::format_args!($($arg)*));
        }
    };
}

#[macro_export]
macro_rules! debug {
    ($($arg:tt)*) => {
        if $crate::log::enabled($crate::log::Level::Debug) {
            $crate::log::write($crate::log::Level::Debug, ::std::format_args!($($arg)*));
        }
    };
}

#[macro_export]
#[allow(unused_macros)]
macro_rules! trace {
    ($($arg:tt)*) => {
        if $crate::log::enabled($crate::log::Level::Trace) {
            $crate::log::write($crate::log::Level::Trace, ::std::format_args!($($arg)*));
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_names_are_parsed() {
        assert_eq!(Filter::parse("off"), Some(Filter::OFF));
        assert_eq!(Filter::parse("error"), Some(Filter::ERROR));
        assert_eq!(Filter::parse("WARN"), Some(Filter::WARN));
        assert_eq!(Filter::parse(" info "), Some(Filter::INFO));
        assert_eq!(Filter::parse("debug"), Some(Filter::DEBUG));
        assert_eq!(Filter::parse("trace"), Some(Filter::TRACE));
        assert_eq!(Filter::parse("chatty"), None);
        assert_eq!(Filter::parse(""), None);
    }

    #[test]
    fn record_is_one_tagged_line() {
        let mut out = Vec::new();
        write_record(&mut out, Level::Warn, format_args!("missing {}", "seat")).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "tailrace: warn: missing seat\n"
        );
    }

    #[test]
    fn filter_admits_levels_up_to_its_threshold() {
        assert!(Filter::WARN.allows(Level::Error));
        assert!(Filter::WARN.allows(Level::Warn));
        assert!(!Filter::WARN.allows(Level::Info));
        assert!(!Filter::INFO.allows(Level::Debug));
        assert!(!Filter::OFF.allows(Level::Error));
    }
}
