use std::path::PathBuf;

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};
use relm4::prelude::*;
use sourceview5::prelude::*;

pub(crate) type DocId = u64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LineEnding {
    #[default]
    Lf,
    CrLf,
    Cr,
}

impl LineEnding {
    pub(crate) fn detect(text: &str) -> Self {
        let crlf = text.matches("\r\n").count();
        let cr = text.matches('\r').count().saturating_sub(crlf);
        let lf = text.matches('\n').count().saturating_sub(crlf);

        if crlf > 0 && crlf >= lf && crlf >= cr {
            Self::CrLf
        } else if cr > 0 && cr > lf {
            Self::Cr
        } else {
            Self::Lf
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
            Self::Cr => "CR",
        }
    }

    pub(crate) fn normalize(self, text: &str) -> String {
        text.replace("\r\n", "\n").replace('\r', "\n")
    }

    pub(crate) fn apply(self, text: &str) -> String {
        match self {
            Self::Lf => text.to_string(),
            Self::CrLf => text.replace('\n', "\r\n"),
            Self::Cr => text.replace('\n', "\r"),
        }
    }
}

pub(crate) struct DecodedText {
    pub(crate) text: String,
    pub(crate) encoding: &'static Encoding,
    pub(crate) bom: bool,
    pub(crate) line_ending: LineEnding,
}

impl DecodedText {
    pub(crate) fn empty() -> Self {
        Self {
            text: String::new(),
            encoding: UTF_8,
            bom: false,
            line_ending: LineEnding::Lf,
        }
    }
}

pub(crate) struct Document {
    pub(crate) id: DocId,
    pub(crate) path: Option<PathBuf>,
    pub(crate) buffer: sourceview5::Buffer,
    pub(crate) view: sourceview5::View,
    pub(crate) scrolled: gtk::ScrolledWindow,
    pub(crate) tab_label: gtk::Label,
    pub(crate) modified: bool,
    pub(crate) encoding: &'static Encoding,
    pub(crate) bom: bool,
    pub(crate) line_ending: LineEnding,
}

impl Document {
    pub(crate) fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_string())
    }

    pub(crate) fn tab_text(&self) -> String {
        if self.modified {
            format!("*{}", self.display_name())
        } else {
            self.display_name()
        }
    }

    pub(crate) fn text(&self) -> String {
        self.buffer
            .text(&self.buffer.start_iter(), &self.buffer.end_iter(), true)
            .to_string()
    }
}

pub(crate) fn decode_bytes(bytes: &[u8]) -> DecodedText {
    let (encoding, bom, body) = match Encoding::for_bom(bytes) {
        Some((encoding, length)) => (encoding, true, &bytes[length..]),
        None => (UTF_8, false, bytes),
    };

    let (text, encoding) = match encoding.decode(body) {
        (text, _, false) => (text.into_owned(), encoding),
        (_, _, true) if encoding == UTF_8 && !bom => {
            let (text, _, _) = WINDOWS_1252.decode(body);
            (text.into_owned(), WINDOWS_1252)
        }
        (text, _, true) => (text.into_owned(), encoding),
    };

    let line_ending = LineEnding::detect(&text);
    DecodedText {
        text: line_ending.normalize(&text),
        encoding,
        bom,
        line_ending,
    }
}

pub(crate) fn bom_bytes(encoding: &'static Encoding) -> &'static [u8] {
    if encoding == UTF_8 {
        b"\xef\xbb\xbf"
    } else if encoding == UTF_16LE {
        b"\xff\xfe"
    } else if encoding == UTF_16BE {
        b"\xfe\xff"
    } else {
        b""
    }
}

pub(crate) fn encode_document(document: &Document) -> Result<Vec<u8>, String> {
    let text = document.text();
    let with_line_endings = document.line_ending.apply(&text);
    let (encoded, _, had_errors) = document.encoding.encode(&with_line_endings);

    if had_errors {
        return Err(format!(
            "{} cannot represent every character in this document. Save it as UTF-8 instead.",
            document.encoding.name()
        ));
    }

    let mut bytes = Vec::with_capacity(encoded.len() + 3);
    if document.bom {
        bytes.extend_from_slice(bom_bytes(document.encoding));
    }
    bytes.extend_from_slice(&encoded);
    Ok(bytes)
}

pub(crate) fn data_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    if let Some(data_home) = std::env::var_os("XDG_DATA_HOME") {
        roots.push(PathBuf::from(data_home).join("rustpad"));
    } else if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join(".local/share/rustpad"));
    }
    roots.push(PathBuf::from("/usr/share/rustpad"));

    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        roots.push(PathBuf::from(manifest).join("data"));
    }

    roots
}

pub(crate) fn register_data_paths() {
    for root in data_roots() {
        let styles = root.join("styles");
        if styles.is_dir() {
            sourceview5::StyleSchemeManager::default()
                .prepend_search_path(styles.to_string_lossy().as_ref());
        }

        let languages = root.join("languages");
        if languages.is_dir() {
            sourceview5::LanguageManager::default()
                .prepend_search_path(languages.to_string_lossy().as_ref());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf8_with_and_without_bom() {
        assert_eq!(decode_bytes(b"hello").text, "hello");
        assert_eq!(decode_bytes(b"\xef\xbb\xbfhello").text, "hello");
        assert!(decode_bytes(b"\xef\xbb\xbfhello").bom);
    }

    #[test]
    fn falls_back_to_windows_1252_for_non_utf8() {
        let decoded = decode_bytes(b"caf\xe9");
        assert_eq!(decoded.text, "caf\u{e9}");
        assert_eq!(decoded.encoding, WINDOWS_1252);
    }

    #[test]
    fn detects_and_normalizes_line_endings() {
        let decoded = decode_bytes(b"one\r\ntwo\r\n");
        assert_eq!(decoded.line_ending, LineEnding::CrLf);
        assert_eq!(decoded.text, "one\ntwo\n");
        assert_eq!(LineEnding::CrLf.apply(&decoded.text), "one\r\ntwo\r\n");
    }
}
