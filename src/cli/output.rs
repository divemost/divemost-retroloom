use crate::api_log::ApiLog;
use serde::Serialize;
use serde_json::{Map, Value};
use std::{
    io::{self, Write},
    sync::{Arc, Mutex},
};

pub type SharedWriter = Arc<Mutex<Box<dyn Write + Send>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Ok,
    Problems,
    Usage,
    Card,
    NoAccount,
    Rejected,
    Quota,
    Network,
    Busy,
    Settings,
    Internal,
    Cancelled,
}

impl Exit {
    pub fn code(self) -> i32 {
        match self {
            Self::Ok => 0,
            Self::Problems => 1,
            Self::Usage => 2,
            Self::Card => 3,
            Self::NoAccount => 4,
            Self::Rejected => 5,
            Self::Quota => 6,
            Self::Network => 7,
            Self::Busy => 8,
            Self::Settings => 9,
            Self::Internal => 70,
            Self::Cancelled => 130,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Failure {
    pub exit: Exit,
    pub code: &'static str,
    pub message: String,
}

impl Failure {
    pub fn new(exit: Exit, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            exit,
            code,
            message: message.into(),
        }
    }

    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(Exit::Usage, "usage", message)
    }

    pub fn card(message: impl Into<String>) -> Self {
        Self::new(Exit::Card, "card", message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(Exit::Internal, "internal", message)
    }
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: &'a str,
    exit: i32,
    message: &'a str,
}

/// A clonable output handle. The writers are shared so the signal task can
/// report the first Ctrl+C without printing outside the caller's test streams.
#[derive(Clone)]
pub struct Output {
    pub command: String,
    pub json: bool,
    pub interactive: bool,
    pub(crate) stdout: SharedWriter,
    pub(crate) stderr: SharedWriter,
}

impl Output {
    pub fn new(
        command: impl Into<String>,
        json: bool,
        interactive: bool,
        stdout: SharedWriter,
        stderr: SharedWriter,
    ) -> Self {
        Self {
            command: command.into(),
            json,
            interactive,
            stdout,
            stderr,
        }
    }

    fn write(writer: &SharedWriter, text: &[u8]) {
        if let Ok(mut writer) = writer.lock() {
            // A closed pipe is a normal end for a command-line consumer. Other
            // output failures cannot be usefully reported through the same stream.
            let _ = writer.write_all(text).and_then(|_| writer.flush());
        }
    }

    fn write_human(writer: &SharedWriter, text: &str) {
        Self::write(writer, terminal_safe(text).as_bytes());
    }

    pub fn stdout(&self, text: &str) {
        if self.json {
            Self::write(&self.stdout, text.as_bytes());
        } else {
            Self::write_human(&self.stdout, text);
        }
    }

    pub fn line(&self, text: &str) {
        self.stdout(&format!("{text}\n"));
    }

    pub fn diagnostic(&self, text: &str) {
        if self.json {
            Self::write(&self.stderr, format!("{text}\n").as_bytes());
        } else {
            Self::write_human(&self.stderr, &format!("{text}\n"));
        }
    }

    pub fn stderr(&self, text: &str) {
        if self.json {
            Self::write(&self.stderr, text.as_bytes());
        } else {
            Self::write_human(&self.stderr, text);
        }
    }

    pub fn progress(&self, text: &str) {
        if self.interactive && !self.json {
            self.diagnostic(text);
        }
    }

    pub fn success<T: Serialize>(&self, payload: T) -> i32 {
        if self.json {
            self.emit(true, None, Some(payload));
        }
        Exit::Ok.code()
    }

    pub fn failure(&self, failure: &Failure) -> i32 {
        if self.json {
            self.emit(false, Some(failure), None::<Value>);
            self.diagnostic(&one_line(&failure.message));
        } else {
            self.diagnostic(&format!("Error: {}", failure.message));
        }
        failure.exit.code()
    }

    /// A completed scrape can have a partial payload and still exit nonzero.
    pub fn failure_with_payload<T: Serialize>(&self, failure: &Failure, payload: T) -> i32 {
        if self.json {
            self.emit(false, Some(failure), Some(payload));
            self.diagnostic(&one_line(&failure.message));
        }
        failure.exit.code()
    }

    fn emit<T: Serialize>(&self, ok: bool, failure: Option<&Failure>, payload: Option<T>) {
        let mut root = Map::new();
        root.insert("schema".into(), Value::from(1));
        root.insert("command".into(), Value::from(self.command.clone()));
        root.insert("ok".into(), Value::from(ok));
        if let Some(payload) = payload {
            match serde_json::to_value(payload) {
                Ok(Value::Object(fields)) => root.extend(fields),
                Ok(_) => {
                    self.diagnostic("Error: Could not encode command output.");
                    return;
                }
                Err(error) => {
                    self.diagnostic(&format!("Error: Could not encode command output: {error}"));
                    return;
                }
            }
        }
        if let Some(failure) = failure {
            let error = ErrorBody {
                code: failure.code,
                exit: failure.exit.code(),
                message: &failure.message,
            };
            match serde_json::to_value(error) {
                Ok(error) => {
                    root.insert("error".into(), error);
                }
                Err(error) => {
                    self.diagnostic(&format!("Error: Could not encode error output: {error}"));
                    return;
                }
            }
        }
        let mut bytes = Vec::new();
        let mut serializer = serde_json::Serializer::with_formatter(&mut bytes, AsciiFormatter);
        if Value::Object(root).serialize(&mut serializer).is_ok() {
            bytes.push(b'\n');
            Self::write(&self.stdout, &bytes);
        }
    }

    pub fn verbose(&self, log: &ApiLog) {
        for entry in log.snapshot() {
            self.diagnostic(&format!(
                "{}  {:8}  {}",
                entry.clock(false),
                entry.level.label(),
                entry.text
            ));
        }
    }
}

fn terminal_safe(text: &str) -> std::borrow::Cow<'_, str> {
    if text.chars().any(|character| {
        matches!(
            character,
            '\u{0000}'..='\u{0008}'
                | '\u{000b}'..='\u{001f}'
                | '\u{007f}'..='\u{009f}'
        )
    }) {
        text.chars()
            .map(|character| {
                if matches!(
                    character,
                    '\u{0000}'..='\u{0008}'
                        | '\u{000b}'..='\u{001f}'
                        | '\u{007f}'..='\u{009f}'
                ) {
                    '\u{fffd}'
                } else {
                    character
                }
            })
            .collect::<String>()
            .into()
    } else {
        text.into()
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// serde_json escapes controls itself. This formatter additionally escapes every
/// non-ASCII scalar as UTF-16 `\uXXXX`, including surrogate pairs when needed.
struct AsciiFormatter;

impl serde_json::ser::Formatter for AsciiFormatter {
    fn write_string_fragment<W>(&mut self, writer: &mut W, fragment: &str) -> io::Result<()>
    where
        W: ?Sized + io::Write,
    {
        let mut start = 0;
        for (index, character) in fragment.char_indices() {
            if character.is_ascii() {
                continue;
            }
            writer.write_all(&fragment.as_bytes()[start..index])?;
            let mut utf16 = [0u16; 2];
            for unit in character.encode_utf16(&mut utf16) {
                write!(writer, "\\u{unit:04x}")?;
            }
            start = index + character.len_utf8();
        }
        writer.write_all(&fragment.as_bytes()[start..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_ascii_and_uses_surrogate_pairs() {
        let mut bytes = Vec::new();
        let mut serializer = serde_json::Serializer::with_formatter(&mut bytes, AsciiFormatter);
        "Café 🎮".serialize(&mut serializer).unwrap();
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            r#""Caf\u00e9 \ud83c\udfae""#
        );
    }

    #[test]
    fn human_text_replaces_terminal_controls_but_keeps_tab_and_newline() {
        assert_eq!(
            terminal_safe("keep\t\n\u{0000}\u{001b}\u{007f}\u{0080}\u{009f}"),
            "keep\t\n\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}"
        );
        assert_eq!(terminal_safe("Café 🎮"), "Café 🎮");
    }

    #[test]
    fn every_documented_exit_code_is_stable() {
        let codes = [
            Exit::Ok,
            Exit::Problems,
            Exit::Usage,
            Exit::Card,
            Exit::NoAccount,
            Exit::Rejected,
            Exit::Quota,
            Exit::Network,
            Exit::Busy,
            Exit::Settings,
            Exit::Internal,
            Exit::Cancelled,
        ]
        .map(Exit::code);
        assert_eq!(codes, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 70, 130]);
    }
}
