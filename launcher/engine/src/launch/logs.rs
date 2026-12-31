use quick_xml::{Reader, XmlVersion, escape::resolve_predefined_entity, events::Event};

fn event_end(input: &str, lower: &str) -> Option<usize> {
    let closing = "</log4j:event>";
    if !lower.contains("</log4j:event") && !lower.contains("/>") {
        return None;
    }
    let mut reader = Reader::from_str(input);
    match reader.read_event().ok()? {
        Event::Start(tag) => match reader.read_to_end(tag.name()) {
            Ok(_) => {}
            Err(quick_xml::Error::IllFormed(
                quick_xml::errors::IllFormedError::MismatchedEndTag { .. },
            )) => return lower.find(closing).map(|i| i + closing.len()),
            Err(_) => return None,
        },
        Event::Empty(_) => {}
        _ => return None,
    }
    usize::try_from(reader.buffer_position()).ok()
}

fn event(input: &str) -> Option<(&'static str, String)> {
    let mut reader = Reader::from_str(input);
    let Event::Start(header) = reader.read_event().ok()? else {
        return None;
    };
    let mut severity = "INFO";
    let mut level = String::new();
    let mut logger = String::new();
    let mut thread = String::new();
    let mut time = String::new();
    for attr in header.attributes() {
        let attr = attr.ok()?;
        let value = attr.normalized_value(XmlVersion::Explicit1_0).ok()?;
        match attr.key.as_ref() {
            b"level" => {
                level = value.trim().to_owned();
                severity = level_name(&level);
            }
            b"logger" => logger = value.trim().to_owned(),
            b"thread" => thread = value.trim().to_owned(),
            b"timestamp" => {
                if value.trim().is_empty() {
                    return None;
                }
                let seconds = value
                    .trim()
                    .parse::<i64>()
                    .unwrap_or_default()
                    .div_euclid(1000);
                let mut local = std::mem::MaybeUninit::<libc::tm>::uninit();
                #[cfg(unix)]
                let valid = !unsafe { libc::localtime_r(&seconds, local.as_mut_ptr()) }.is_null();
                #[cfg(windows)]
                let valid = unsafe { libc::localtime_s(local.as_mut_ptr(), &seconds) } == 0;
                if valid {
                    let t = unsafe { local.assume_init() };
                    time = format!("{:02}:{:02}:{:02}", t.tm_hour, t.tm_min, t.tm_sec);
                }
            }
            _ => {}
        }
    }
    if logger.is_empty() {
        return None;
    }
    let mut message = String::new();
    let mut found = false;
    let mut inside = false;
    loop {
        match reader.read_event().ok()? {
            Event::Empty(tag) if tag.name().as_ref().eq_ignore_ascii_case(b"log4j:Message") => {
                message.clear();
                found = true;
            }
            Event::Start(tag) if tag.name().as_ref().eq_ignore_ascii_case(b"log4j:Message") => {
                message.clear();
                inside = true;
                found = true;
            }
            Event::End(tag) if tag.name().as_ref().eq_ignore_ascii_case(b"log4j:Message") => {
                inside = false
            }
            Event::Text(text) if inside => message.push_str(&text.decode().ok()?),
            Event::CData(text) if inside => message.push_str(&text.decode().ok()?),
            Event::GeneralRef(reference) if inside => {
                if let Some(ch) = reference.resolve_char_ref().ok()? {
                    message.push(ch);
                } else {
                    message.push_str(resolve_predefined_entity(&reference.decode().ok()?)?);
                }
            }
            Event::DocType(_) => return None,
            Event::Eof => break,
            _ => {}
        }
    }
    if !found || inside {
        return None;
    }
    Some((
        severity,
        format!("[{time}] [{thread}/{level}] [{logger}]: {message}"),
    ))
}

fn level_name(value: &str) -> &'static str {
    match value.to_ascii_uppercase().as_str() {
        "LAUNCHER" => "LAUNCHER",
        "TRACE" => "TRACE",
        "DEBUG" => "DEBUG",
        "INFO" => "INFO",
        "MESSAGE" => "MESSAGE",
        "WARN" | "WARNING" => "WARNING",
        "ERROR" | "CRITICAL" => "ERROR",
        "FATAL" => "FATAL",
        _ => "UNKNOWN",
    }
}

#[derive(Default)]
pub(super) struct Stream {
    pending: String,
    previous: Option<&'static str>,
}

impl Stream {
    fn plain(&mut self, line: &str, emit: &mut impl FnMut(&str, &str)) {
        let (level, line) = line
            .strip_prefix("!![")
            .and_then(|value| value.split_once("]!"))
            .map_or(("UNKNOWN", line), |(name, text)| (level_name(name), text));
        let modern = line
            .strip_prefix('[')
            .and_then(|text| text.split_once("] ["))
            .and_then(|(_, rest)| rest.split_once(']'))
            .and_then(|(prefix, _)| prefix.split_once('/'))
            .map(|(_, name)| level_name(name));
        let severity = if level != "UNKNOWN" {
            level
        } else if let Some(level) = modern {
            level
        } else if ["[INFO]", "[CONFIG]", "[FINE]", "[FINER]", "[FINEST]"]
            .iter()
            .any(|tag| line.contains(tag))
        {
            "INFO"
        } else if line.contains("[SEVERE]") || line.contains("[STDERR]") {
            "ERROR"
        } else if line.contains("[WARNING]") {
            "WARNING"
        } else if line.contains("[DEBUG]") {
            "DEBUG"
        } else if line.contains("Exception: ")
            || line.contains("Throwable: ")
            || line.starts_with("Caused by: ")
            || line.starts_with("Exception in thread")
        {
            "ERROR"
        } else if line.contains("overwriting existing") {
            "FATAL"
        } else if line.starts_with([' ', '\t']) {
            self.previous.unwrap_or("UNKNOWN")
        } else {
            "UNKNOWN"
        };
        self.previous = Some(severity);
        emit(severity, line);
    }

    pub(super) fn push(&mut self, line: &str, mut emit: impl FnMut(&str, &str)) {
        if self.pending.is_empty() && !line.contains('<') {
            return self.plain(line, &mut emit);
        }
        if !self.pending.is_empty() {
            self.pending.push('\n');
        }
        self.pending.push_str(line);
        if !line.contains('>')
            && self.pending.len() <= 1024 * 1024
            && self.pending.len() > line.len()
        {
            return;
        }
        let content = std::mem::take(&mut self.pending);
        let lower = content.to_ascii_lowercase();
        let mut remaining = content.as_str();
        let mut search = lower.as_str();
        loop {
            let Some(index) = search
                .match_indices("<log4j:event")
                .find(|(i, m)| {
                    let suffix = &search[*i + m.len()..];
                    suffix.is_empty()
                        || suffix.starts_with(|c: char| c.is_whitespace() || matches!(c, '>' | '/'))
                })
                .map(|(i, _)| i)
            else {
                if !remaining.is_empty() || content.is_empty() {
                    self.plain(remaining, &mut emit);
                }
                return;
            };
            if !remaining[..index].trim().is_empty() {
                self.plain(&remaining[..index], &mut emit);
            }
            remaining = &remaining[index..];
            search = &search[index..];
            let Some(end) = event_end(remaining, search) else {
                if remaining.len() <= 1024 * 1024 {
                    self.pending = remaining.to_owned();
                } else {
                    self.plain(remaining, &mut emit);
                }
                return;
            };
            if let Some((level, message)) = event(&remaining[..end]) {
                self.previous = Some(level);
                emit(level, &message);
            } else {
                emit(
                    "ERROR",
                    "[Log4j Parse Error] Failed to parse log4j log event.",
                );
                self.plain(&remaining[..end], &mut emit);
            }
            remaining = &remaining[end..];
            search = &search[end..];
        }
    }

    pub(super) fn flush(&mut self, mut emit: impl FnMut(&str, &str)) {
        if !self.pending.is_empty() {
            let rest = std::mem::take(&mut self.pending);
            self.plain(&rest, &mut emit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_prefixes_and_legacy_forge_messages_keep_their_levels() {
        let mut stream = Stream::default();
        for (input, expected, message) in [
            ("!![LAUNCHER]!ready", "LAUNCHER", "ready"),
            ("!![Critical]!crash", "ERROR", "crash"),
            (
                "[12:41:02] [Main/INFO]: Exception: handled",
                "INFO",
                "[12:41:02] [Main/INFO]: Exception: handled",
            ),
            (
                "[12:41:02] [Main/WARN]: [ERROR] from old logger",
                "WARNING",
                "[12:41:02] [Main/WARN]: [ERROR] from old logger",
            ),
            ("!![ERROR]!crash", "ERROR", "crash"),
            ("\tat example", "ERROR", "\tat example"),
            ("[CONFIG] config", "INFO", "[CONFIG] config"),
            ("[FINE] trace", "INFO", "[FINE] trace"),
            ("[FINER] trace", "INFO", "[FINER] trace"),
            ("[FINEST] trace", "INFO", "[FINEST] trace"),
            ("[SEVERE] problem", "ERROR", "[SEVERE] problem"),
            ("[STDERR] text", "ERROR", "[STDERR] text"),
            ("[WARNING] old", "WARNING", "[WARNING] old"),
            (
                "overwriting existing block",
                "FATAL",
                "overwriting existing block",
            ),
        ] {
            let mut emitted = 0;
            stream.push(input, |level, value| {
                assert_eq!(level, expected);
                assert_eq!(value, message);
                emitted += 1;
            });
            assert_eq!(emitted, 1);
        }
        let event = r#"<log4j:Event logger="Game" level="CRITICAL"><log4j:Message>crash</log4j:Message></log4j:Event>"#;
        stream.push(event, |level, text| {
            assert_eq!(level, "ERROR");
            assert!(text.ends_with("[Game]: crash"));
        });
    }

    #[test]
    fn complete_event_names_may_end_a_line_and_quoted_closing_tags_are_text() {
        let mut stream = Stream::default();
        let mut messages = Vec::new();
        let mut emit = |level: &str, text: &str| messages.push((level.to_owned(), text.to_owned()));
        for line in [
            "<",
            "prefix <log4j:eventually",
            "before <log4j:Event",
            r#" logger="Game" thread="Main" level="Info">"#,
            "<log4j:Message><![CDATA[example </log4j:Event>",
            "end]]></log4j:Message></log4j:Event>after",
            r#"<log4j:Event logger="Idle"><log4j:Message/></log4j:Event>"#,
            "<log4j:Event",
        ] {
            stream.push(line, &mut emit);
        }
        stream.flush(&mut emit);
        assert_eq!(messages.len(), 7);
        assert_eq!(messages[0].1, "<");
        assert_eq!(messages[1].1, "prefix <log4j:eventually");
        assert_eq!(messages[2].1, "before ");
        assert_eq!(messages[3].0, "INFO");
        assert!(
            messages[3]
                .1
                .ends_with("[Main/Info] [Game]: example </log4j:Event>\nend")
        );
        assert_eq!(messages[4].1, "after");
        assert_eq!(messages[5], ("INFO".into(), "[] [/] [Idle]: ".into()));
        assert_eq!(messages[6].1, "<log4j:Event");
    }

    #[test]
    fn unmarked_lines_defer_to_the_gui_and_explicit_levels_take_precedence() {
        for (line, expected) in [
            ("NOTICE: starting", "UNKNOWN"),
            ("123.4 WARN: detail", "UNKNOWN"),
            ("errorless launch", "UNKNOWN"),
            ("[INFO] Exception: already handled", "INFO"),
            ("[DEBUG] Throwable: example", "DEBUG"),
            ("[STDERR] output", "ERROR"),
            ("[WARNING] [ERROR] output", "WARNING"),
        ] {
            let mut stream = Stream::default();
            let mut rows = Vec::new();
            stream.push(line, |level, text| {
                rows.push((level.to_owned(), text.to_owned()))
            });
            assert_eq!(rows, [(expected.to_owned(), line.to_owned())]);
        }
    }

    #[test]
    fn multiline_log4j_and_plain_text_stay_in_order() {
        let mut stream = Stream::default();
        let mut messages = Vec::new();
        let mut emit = |level: &str, text: &str| messages.push((level.to_owned(), text.to_owned()));
        stream.push("before <log4j:Event logger=\"Game\" level=\"WARN\" timestamp=\"1700000000000\" thread=\"main\">", &mut emit);
        stream.push("<log4j:Message><![CDATA[one < two", &mut emit);
        stream.push(
            "second]]> &amp; &#33;</log4j:Message></log4j:Event>after",
            &mut emit,
        );
        stream.push("plain >w<", &mut emit);
        stream.push("<log4j:Event level=\"ERROR\"></log4j:Event>", &mut emit);
        assert_eq!(messages[0].1, "before ");
        assert_eq!(messages[1].0, "WARNING");
        assert!(
            messages[1]
                .1
                .ends_with("[main/WARN] [Game]: one < two\nsecond & !")
        );
        assert_eq!(messages[2].1, "after");
        assert_eq!(messages[3].1, "plain >w<");
        assert_eq!(messages[4].0, "ERROR");
        assert!(messages[4].1.contains("Log4j Parse Error"));
    }
}
