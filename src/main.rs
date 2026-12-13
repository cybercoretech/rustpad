use std::cell::Cell;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use relm4::prelude::*;
use serde::{Deserialize, Serialize};
use sourceview5::prelude::*;

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};

type DocId = u64;

#[derive(Debug, Clone)]
enum AppMsg {
    NewTab,
    Open,
    OpenPath(PathBuf),
    Save,
    SaveAs,
    SaveFile(DocId, PathBuf),
    SaveCanceled,
    ModifiedChanged(DocId),
    CursorMoved(DocId),
    TabSwitched,
    CloseTab(DocId),
    CloseActiveTab,
    CloseTabDiscard(DocId),
    CloseTabSave(DocId),
    QuitRequested,
    DiscardAllAndClose,
    SaveAllAndClose,
    SaveActiveAndQuit,
    DialogFinished,
    OpenSearch,
    OpenReplace,
    SearchClosed,
    SearchTextChanged(String),
    ReplaceTextChanged(String),
    SetCaseSensitive(bool),
    SetRegex(bool),
    FindNext,
    FindPrevious,
    ReplaceOne,
    ReplaceAll,
    OpenPreferences,
    PreferencesClosed,
    SetFont(String),
    SetFontSize(u32),
    SetWordWrap(bool),
    SetLineNumbers(bool),
    SetTabWidth(u32),
    SetDarkMode(bool),
    ToggleLineNumbers,
    ToggleWordWrap,
    ToggleHighlightCurrentLine,
    ToggleRightMargin,
    ToggleDarkMode,
    SetHighlightCurrentLine(bool),
    SetRightMargin(bool),
    SetAutoIndent(bool),
    SetInsertSpaces(bool),
    SetAutosave(bool),
    SetAutosaveInterval(u32),
    AutosaveTick,
    SetLanguage(usize),
    SetStyleScheme(Option<String>),
    SetPluginEnabled(String, bool),
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Print,
    ToggleFullscreen,
    RunPlugin(String),
    NewDocumentFromPlugin(String),
    PluginResult {
        command_id: String,
        result: Result<ExternalResult, String>,
    },
    About,
    Error(String),
}

#[derive(Clone, Copy)]
enum AfterSave {
    CloseTab(DocId),
    Quit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LineEnding {
    #[default]
    Lf,
    CrLf,
    Cr,
}

impl LineEnding {
    fn detect(text: &str) -> Self {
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

    fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
            Self::Cr => "CR",
        }
    }

    fn normalize(self, text: &str) -> String {
        text.replace("\r\n", "\n").replace('\r', "\n")
    }

    fn apply(self, text: &str) -> String {
        match self {
            Self::Lf => text.to_string(),
            Self::CrLf => text.replace('\n', "\r\n"),
            Self::Cr => text.replace('\n', "\r"),
        }
    }
}

struct DecodedText {
    text: String,
    encoding: &'static Encoding,
    bom: bool,
    line_ending: LineEnding,
}

impl DecodedText {
    fn empty() -> Self {
        Self {
            text: String::new(),
            encoding: UTF_8,
            bom: false,
            line_ending: LineEnding::Lf,
        }
    }
}

struct Document {
    id: DocId,
    path: Option<PathBuf>,
    buffer: sourceview5::Buffer,
    view: sourceview5::View,
    scrolled: gtk::ScrolledWindow,
    tab_label: gtk::Label,
    modified: bool,
    encoding: &'static Encoding,
    bom: bool,
    line_ending: LineEnding,
}

impl Document {
    fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_string())
    }

    fn tab_text(&self) -> String {
        if self.modified {
            format!("*{}", self.display_name())
        } else {
            self.display_name()
        }
    }

    fn text(&self) -> String {
        self.buffer
            .text(&self.buffer.start_iter(), &self.buffer.end_iter(), true)
            .to_string()
    }
}

struct PluginContext<'a> {
    buffer: &'a sourceview5::Buffer,
    view: &'a sourceview5::View,
    window: &'a gtk::ApplicationWindow,
    path: Option<&'a Path>,
    sender: &'a ComponentSender<AppModel>,
}

impl PluginContext<'_> {
    fn text(&self) -> String {
        self.buffer
            .text(&self.buffer.start_iter(), &self.buffer.end_iter(), true)
            .to_string()
    }

    fn selected_text(&self) -> Option<String> {
        self.buffer
            .selection_bounds()
            .map(|(start, end)| self.buffer.text(&start, &end, true).to_string())
    }

    fn transform(&self, transform: impl FnOnce(&str) -> String) {
        if let Some((mut start, mut end)) = self.buffer.selection_bounds() {
            let selected = self.buffer.text(&start, &end, true).to_string();
            self.buffer.delete(&mut start, &mut end);
            self.buffer.insert(&mut start, &transform(&selected));
        } else {
            let cursor = self.buffer.cursor_position();
            let replaced = transform(&self.text());
            self.buffer.set_text(&replaced);
            let iter = self.buffer.iter_at_offset(cursor);
            self.buffer.place_cursor(&iter);
        }
    }

    fn insert_at_cursor(&self, value: &str) {
        let mut iter = self.buffer.iter_at_mark(&self.buffer.get_insert());
        self.buffer.insert(&mut iter, value);
        self.view.scroll_to_iter(&mut iter, 0.0, false, 0.0, 0.0);
    }

    fn open_in_new_tab(&self, text: &str) {
        self.sender
            .input(AppMsg::NewDocumentFromPlugin(text.to_string()));
    }

    fn notify(&self, title: &str, detail: &str) {
        let dialog = gtk::AlertDialog::builder()
            .message(title)
            .detail(detail)
            .build();
        dialog.show(Some(self.window));
    }
}

#[derive(Clone)]
struct PluginInfo {
    name: String,
    description: String,
    version: String,
}

#[derive(Clone)]
enum CommandAction {
    Builtin(fn(&PluginContext)),
    External { script: PathBuf, command: String },
}

#[derive(Clone)]
struct PluginCommand {
    id: String,
    label: String,
    description: String,
    action: CommandAction,
}

trait Plugin {
    fn info(&self) -> PluginInfo;
    fn commands(&self) -> Vec<PluginCommand>;
}

fn builtin_command(id: &str, label: &str, run: fn(&PluginContext)) -> PluginCommand {
    PluginCommand {
        id: id.to_string(),
        label: label.to_string(),
        description: String::new(),
        action: CommandAction::Builtin(run),
    }
}

struct WordCountPlugin;

impl Plugin for WordCountPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Word Count".to_string(),
            description: "Count words, lines and characters".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![builtin_command("word-count", "Count Words", count_words)]
    }
}

struct TransformPlugin;

impl Plugin for TransformPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Transform".to_string(),
            description: "Change the case of the selection".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![
            builtin_command("uppercase", "Uppercase Selection", uppercase_selection),
            builtin_command("lowercase", "Lowercase Selection", lowercase_selection),
            builtin_command(
                "open-selection-tab",
                "Open Selection in New Tab",
                open_selection_in_tab,
            ),
        ]
    }
}

fn count_words(context: &PluginContext) {
    let text = context
        .buffer
        .text(
            &context.buffer.start_iter(),
            &context.buffer.end_iter(),
            true,
        )
        .to_string();
    let source = context
        .path
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Untitled".to_string());

    let dialog = gtk::AlertDialog::builder()
        .message("Word count")
        .detail(format!(
            "{source}\n{} words\n{} lines\n{} characters",
            text.split_whitespace().count(),
            text.lines().count(),
            text.chars().count()
        ))
        .build();
    dialog.show(Some(context.window));
}

fn transform_selection(context: &PluginContext, transform: fn(&str) -> String) {
    let Some((start, end)) = context.buffer.selection_bounds() else {
        let dialog = gtk::AlertDialog::builder()
            .message("Nothing selected")
            .detail("Select some text first.")
            .build();
        dialog.show(Some(context.window));
        return;
    };

    let selected = context.buffer.text(&start, &end, true).to_string();
    let mut start = start;
    let mut end = end;
    context.buffer.delete(&mut start, &mut end);
    context.buffer.insert(&mut start, &transform(&selected));
}

fn uppercase_selection(context: &PluginContext) {
    transform_selection(context, str::to_uppercase);
}

fn lowercase_selection(context: &PluginContext) {
    transform_selection(context, str::to_lowercase);
}

fn open_selection_in_tab(context: &PluginContext) {
    match context.selected_text() {
        Some(text) if !text.is_empty() => context.open_in_new_tab(&text),
        _ => context.notify("Nothing selected", "Select some text first."),
    }
}

struct LineToolsPlugin;

impl Plugin for LineToolsPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Line Tools".to_string(),
            description: "Sort, reverse, deduplicate and clean lines".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![
            builtin_command("lines-sort", "Sort Lines", sort_lines),
            builtin_command("lines-reverse", "Reverse Lines", reverse_lines),
            builtin_command("lines-dedupe", "Remove Duplicate Lines", dedupe_lines),
            builtin_command(
                "lines-trim",
                "Trim Trailing Whitespace",
                trim_trailing_whitespace,
            ),
        ]
    }
}

struct DataToolsPlugin;

impl Plugin for DataToolsPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Data Tools".to_string(),
            description: "Format JSON and encode or decode base64".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![
            builtin_command("data-json-pretty", "Format JSON", json_pretty),
            builtin_command("data-json-minify", "Minify JSON", json_minify),
            builtin_command("data-base64-encode", "Base64 Encode", base64_encode),
            builtin_command("data-base64-decode", "Base64 Decode", base64_decode),
        ]
    }
}

struct InsertToolsPlugin;

impl Plugin for InsertToolsPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Insert Tools".to_string(),
            description: "Insert generated text at the cursor".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![builtin_command(
            "insert-timestamp",
            "Insert Date and Time",
            insert_timestamp,
        )]
    }
}

fn map_lines(text: &str, map: impl FnOnce(Vec<&str>) -> Vec<String>) -> String {
    let trailing = text.ends_with('\n');
    let lines = text.lines().collect();
    let mut result = map(lines).join("\n");
    if trailing {
        result.push('\n');
    }
    result
}

fn sort_lines(context: &PluginContext) {
    context.transform(|text| {
        map_lines(text, |mut lines| {
            lines.sort_unstable();
            lines.into_iter().map(str::to_string).collect()
        })
    });
}

fn reverse_lines(context: &PluginContext) {
    context.transform(|text| {
        map_lines(text, |mut lines| {
            lines.reverse();
            lines.into_iter().map(str::to_string).collect()
        })
    });
}

fn dedupe_lines(context: &PluginContext) {
    context.transform(|text| {
        map_lines(text, |lines| {
            let mut seen = std::collections::HashSet::new();
            lines
                .into_iter()
                .filter(|line| seen.insert(line.to_string()))
                .map(str::to_string)
                .collect()
        })
    });
}

fn trim_trailing_whitespace(context: &PluginContext) {
    context.transform(|text| {
        map_lines(text, |lines| {
            lines
                .into_iter()
                .map(|line| line.trim_end().to_string())
                .collect()
        })
    });
}

fn json_pretty(context: &PluginContext) {
    context.transform(
        |text| match serde_json::from_str::<serde_json::Value>(text) {
            Ok(value) => serde_json::to_string_pretty(&value).unwrap_or_else(|_| text.to_string()),
            Err(error) => {
                context.notify("Invalid JSON", &error.to_string());
                text.to_string()
            }
        },
    );
}

fn json_minify(context: &PluginContext) {
    context.transform(
        |text| match serde_json::from_str::<serde_json::Value>(text) {
            Ok(value) => serde_json::to_string(&value).unwrap_or_else(|_| text.to_string()),
            Err(error) => {
                context.notify("Invalid JSON", &error.to_string());
                text.to_string()
            }
        },
    );
}

fn base64_encode(context: &PluginContext) {
    context.transform(|text| STANDARD.encode(text.as_bytes()));
}

fn base64_decode(context: &PluginContext) {
    context.transform(|text| match STANDARD.decode(text.trim()) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) => {
            context.notify("Invalid base64", &error.to_string());
            text.to_string()
        }
    });
}

fn insert_timestamp(context: &PluginContext) {
    let timestamp = gtk::glib::DateTime::now_local()
        .and_then(|date| date.format("%Y-%m-%d %H:%M:%S"))
        .map(|text| text.to_string())
        .unwrap_or_else(|_| "now".to_string());
    context.insert_at_cursor(&timestamp);
}

struct CaseToolsPlugin;

impl Plugin for CaseToolsPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Case Tools".to_string(),
            description: "Convert text between naming conventions".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![
            builtin_command("case-snake", "snake_case", to_snake_case),
            builtin_command("case-kebab", "kebab-case", to_kebab_case),
            builtin_command("case-camel", "camelCase", to_camel_case),
            builtin_command("case-pascal", "PascalCase", to_pascal_case),
            builtin_command("case-title", "Title Case", to_title_case),
        ]
    }
}

struct TextToolsPlugin;

impl Plugin for TextToolsPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Text Tools".to_string(),
            description: "Clean, escape and extract text".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![
            builtin_command(
                "text-remove-blank-lines",
                "Remove Blank Lines",
                remove_blank_lines,
            ),
            builtin_command("text-collapse-spaces", "Collapse Spaces", collapse_spaces),
            builtin_command("text-strip-html", "Strip HTML Tags", strip_html_tags),
            builtin_command("text-url-encode", "URL Encode", url_encode),
            builtin_command("text-url-decode", "URL Decode", url_decode),
            builtin_command("text-html-escape", "HTML Escape", html_escape),
            builtin_command("text-html-unescape", "HTML Unescape", html_unescape),
            builtin_command("text-extract-urls", "Extract URLs", extract_urls),
            builtin_command("text-extract-emails", "Extract Emails", extract_emails),
        ]
    }
}

struct NumberToolsPlugin;

impl Plugin for NumberToolsPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Number Tools".to_string(),
            description: "Sum and shift numbers".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![
            builtin_command("number-sum", "Sum Numbers", sum_numbers),
            builtin_command("number-increment", "Increment Numbers", increment_numbers),
            builtin_command("number-decrement", "Decrement Numbers", decrement_numbers),
        ]
    }
}

struct CodeToolsPlugin;

impl Plugin for CodeToolsPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Code Tools".to_string(),
            description: "Line-level editing helpers".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![
            builtin_command(
                "code-toggle-comment",
                "Toggle // Comment",
                toggle_line_comment,
            ),
            builtin_command("code-duplicate-line", "Duplicate Line", duplicate_line),
            builtin_command("code-delete-line", "Delete Line", delete_line),
            builtin_command("code-join-lines", "Join Lines", join_lines),
            builtin_command("code-indent", "Indent", indent_lines),
            builtin_command("code-unindent", "Unindent", unindent_lines),
        ]
    }
}

struct GeneratorPlugin;

impl Plugin for GeneratorPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Generators".to_string(),
            description: "Insert generated text".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![
            builtin_command("generate-uuid", "Insert UUID", insert_uuid),
            builtin_command("generate-lorem", "Insert Lorem Ipsum", insert_lorem),
        ]
    }
}

struct MarkdownToolsPlugin;

impl Plugin for MarkdownToolsPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Markdown Tools".to_string(),
            description: "Helpers for Markdown documents".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![
            builtin_command("markdown-checkbox", "Toggle Checkbox", toggle_checkbox),
            builtin_command("markdown-code-fence", "Wrap in Code Fence", code_fence),
        ]
    }
}

struct PathToolsPlugin;

impl Plugin for PathToolsPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "Path Tools".to_string(),
            description: "Insert details about the current file".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![
            builtin_command("path-insert", "Insert File Path", insert_file_path),
            builtin_command("path-name", "Insert File Name", insert_file_name),
        ]
    }
}

fn split_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut previous_lower = false;

    for character in text.chars() {
        if !character.is_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            previous_lower = false;
        } else {
            if character.is_uppercase() && previous_lower && !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            previous_lower = character.is_lowercase() || character.is_numeric();
            current.push(character);
        }
    }

    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn capitalize(word: &str) -> String {
    let mut characters = word.chars();
    match characters.next() {
        Some(first) => {
            first.to_uppercase().collect::<String>() + &characters.as_str().to_lowercase()
        }
        None => String::new(),
    }
}

fn to_snake_case(context: &PluginContext) {
    context.transform(|text| {
        split_words(text)
            .iter()
            .map(|word| word.to_lowercase())
            .collect::<Vec<_>>()
            .join("_")
    });
}

fn to_kebab_case(context: &PluginContext) {
    context.transform(|text| {
        split_words(text)
            .iter()
            .map(|word| word.to_lowercase())
            .collect::<Vec<_>>()
            .join("-")
    });
}

fn to_camel_case(context: &PluginContext) {
    context.transform(|text| {
        split_words(text)
            .iter()
            .enumerate()
            .map(|(index, word)| {
                if index == 0 {
                    word.to_lowercase()
                } else {
                    capitalize(word)
                }
            })
            .collect::<String>()
    });
}

fn to_pascal_case(context: &PluginContext) {
    context.transform(|text| {
        split_words(text)
            .iter()
            .map(|word| capitalize(word))
            .collect::<String>()
    });
}

fn to_title_case(context: &PluginContext) {
    context.transform(|text| {
        split_words(text)
            .iter()
            .map(|word| capitalize(word))
            .collect::<Vec<_>>()
            .join(" ")
    });
}

fn remove_blank_lines(context: &PluginContext) {
    context.transform(|text| {
        text.lines()
            .filter(|line| !line.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    });
}

fn collapse_spaces(context: &PluginContext) {
    context.transform(|text| {
        text.lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join("\n")
    });
}

fn strip_html_tags(context: &PluginContext) {
    context.transform(|text| {
        let mut result = String::new();
        let mut inside_tag = false;
        for character in text.chars() {
            match character {
                '<' => inside_tag = true,
                '>' => inside_tag = false,
                _ if !inside_tag => result.push(character),
                _ => {}
            }
        }
        result
    });
}

fn url_encode_text(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            b' ' => "%20".to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn url_decode_text(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut result = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                match std::str::from_utf8(&bytes[index + 1..index + 3])
                    .ok()
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                {
                    Some(byte) => {
                        result.push(byte);
                        index += 3;
                    }
                    None => {
                        result.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            b'+' => {
                result.push(b' ');
                index += 1;
            }
            byte => {
                result.push(byte);
                index += 1;
            }
        }
    }

    String::from_utf8_lossy(&result).into_owned()
}

fn url_encode(context: &PluginContext) {
    context.transform(url_encode_text);
}

fn url_decode(context: &PluginContext) {
    context.transform(url_decode_text);
}

fn html_escape(context: &PluginContext) {
    context.transform(|text| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;")
    });
}

fn html_unescape(context: &PluginContext) {
    context.transform(|text| {
        text.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    });
}

fn extract_urls(context: &PluginContext) {
    context.transform(|text| {
        let mut urls: Vec<String> = Vec::new();
        for token in text.split_whitespace() {
            let candidate = token.trim_matches(|character: char| {
                matches!(character, '"' | '\'' | ')' | ']' | '}' | ',' | '.' | ';')
            });
            if (candidate.starts_with("http://") || candidate.starts_with("https://"))
                && !urls.iter().any(|url| url == candidate)
            {
                urls.push(candidate.to_string());
            }
        }
        urls.join("\n")
    });
}

fn extract_emails(context: &PluginContext) {
    context.transform(|text| {
        let mut emails: Vec<String> = Vec::new();
        for token in text.split_whitespace() {
            let candidate = token.trim_matches(|character: char| {
                matches!(
                    character,
                    '<' | '>' | '(' | ')' | '[' | ']' | ',' | ';' | ':'
                )
            });
            let mut parts = candidate.split('@');
            if let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next())
                && !local.is_empty()
                && domain.contains('.')
                && !emails.iter().any(|email| email == candidate)
            {
                emails.push(candidate.to_string());
            }
        }
        emails.join("\n")
    });
}

fn numbers_in(text: &str) -> Vec<f64> {
    text.split(|character: char| {
        !(character.is_ascii_digit() || character == '.' || character == '-')
    })
    .filter(|token| !token.is_empty() && *token != "-")
    .filter_map(|token| token.parse::<f64>().ok())
    .collect()
}

fn sum_numbers(context: &PluginContext) {
    let numbers = numbers_in(&context.text());
    if numbers.is_empty() {
        context.notify("No numbers", "The document contains no numbers.");
        return;
    }
    let sum: f64 = numbers.iter().sum();
    let formatted = if sum.fract() == 0.0 {
        format!("{sum:.0}")
    } else {
        format!("{sum}")
    };
    context.insert_at_cursor(&formatted);
}

fn shift_numbers(text: &str, delta: i64) -> String {
    let mut result = String::new();
    let mut index = 0;
    let bytes = text.as_bytes();

    while index < bytes.len() {
        if bytes[index].is_ascii_digit()
            && (index == 0 || !bytes[index - 1].is_ascii_alphanumeric())
        {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            match text[start..index].parse::<i64>() {
                Ok(number) => result.push_str(&(number + delta).to_string()),
                Err(_) => result.push_str(&text[start..index]),
            }
        } else {
            let character = text[index..].chars().next().unwrap();
            result.push(character);
            index += character.len_utf8();
        }
    }

    result
}

fn increment_numbers(context: &PluginContext) {
    context.transform(|text| shift_numbers(text, 1));
}

fn decrement_numbers(context: &PluginContext) {
    context.transform(|text| shift_numbers(text, -1));
}

fn current_line_bounds(buffer: &sourceview5::Buffer) -> (gtk::TextIter, gtk::TextIter) {
    let iter = buffer.iter_at_mark(&buffer.get_insert());
    let mut start = iter;
    start.set_line_offset(0);
    let mut end = iter;
    end.set_line_offset(0);
    if !end.ends_line() {
        end.forward_to_line_end();
    }
    if end.forward_line() {
        // end is now the start of the next line, including the newline
    }
    (start, end)
}

fn toggle_line_comment(context: &PluginContext) {
    let buffer = context.buffer;
    let (start, end) = match buffer.selection_bounds() {
        Some((start, end)) => {
            let mut start = start;
            start.set_line_offset(0);
            let mut end = end;
            if !end.ends_line() {
                end.forward_to_line_end();
            }
            (start, end)
        }
        None => current_line_bounds(buffer),
    };

    let text = buffer.text(&start, &end, true).to_string();
    let commented = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .all(|line| line.trim_start().starts_with("//"));

    let replacement = text
        .lines()
        .map(|line| {
            if line.trim().is_empty() {
                line.to_string()
            } else if commented {
                let trimmed = line.trim_start();
                let without = trimmed.strip_prefix("//").unwrap_or(trimmed);
                let without = without.strip_prefix(' ').unwrap_or(without);
                let indent = &line[..line.len() - trimmed.len()];
                format!("{indent}{without}")
            } else {
                format!("// {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    let mut start = start;
    let mut end = end;
    buffer.delete(&mut start, &mut end);
    buffer.insert(&mut start, &replacement);
}

fn duplicate_line(context: &PluginContext) {
    let buffer = context.buffer;
    let (start, end) = current_line_bounds(buffer);
    let text = buffer.text(&start, &end, true).to_string();
    let mut at = end;
    if text.ends_with('\n') {
        buffer.insert(&mut at, &text);
    } else {
        buffer.insert(&mut at, &format!("\n{text}"));
    }
}

fn delete_line(context: &PluginContext) {
    let buffer = context.buffer;
    let (mut start, mut end) = current_line_bounds(buffer);
    buffer.delete(&mut start, &mut end);
}

fn join_lines(context: &PluginContext) {
    context.transform(|text| text.lines().map(str::trim).collect::<Vec<_>>().join(" "));
}

fn indent_lines(context: &PluginContext) {
    context.transform(|text| {
        text.lines()
            .map(|line| format!("    {line}"))
            .collect::<Vec<_>>()
            .join("\n")
    });
}

fn unindent_lines(context: &PluginContext) {
    context.transform(|text| {
        text.lines()
            .map(|line| {
                line.strip_prefix("    ")
                    .or_else(|| line.strip_prefix('\t'))
                    .or_else(|| line.strip_prefix(' '))
                    .unwrap_or(line)
            })
            .collect::<Vec<_>>()
            .join("\n")
    });
}

fn insert_uuid(context: &PluginContext) {
    context.insert_at_cursor(&gtk::glib::uuid_string_random());
}

fn insert_lorem(context: &PluginContext) {
    context.insert_at_cursor(
        "Lorem ipsum dolor sit amet, consectetur adipiscing elit. Sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.",
    );
}

fn toggle_checkbox(context: &PluginContext) {
    let buffer = context.buffer;
    let (start, end) = match buffer.selection_bounds() {
        Some(bounds) => bounds,
        None => current_line_bounds(buffer),
    };
    let text = buffer.text(&start, &end, true).to_string();
    let replacement = text
        .lines()
        .map(|line| {
            if let Some(position) = line.find("[ ]") {
                format!("{}[x]{}", &line[..position], &line[position + 3..])
            } else if let Some(position) = line.find("[x]") {
                format!("{}[ ]{}", &line[..position], &line[position + 3..])
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut start = start;
    let mut end = end;
    buffer.delete(&mut start, &mut end);
    buffer.insert(&mut start, &replacement);
}

fn code_fence(context: &PluginContext) {
    context.transform(|text| format!("```\n{text}\n```"));
}

fn insert_file_path(context: &PluginContext) {
    let value = context
        .path
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "Untitled".to_string());
    context.insert_at_cursor(&value);
}

fn insert_file_name(context: &PluginContext) {
    let value = context
        .path
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Untitled".to_string());
    context.insert_at_cursor(&value);
}

#[derive(Deserialize)]
struct ExternalPluginManifest {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    version: String,
    commands: Vec<ExternalCommandManifest>,
}

#[derive(Deserialize)]
struct ExternalCommandManifest {
    id: String,
    label: String,
    #[serde(default)]
    description: String,
    script: String,
}

struct ExternalPlugin {
    info: PluginInfo,
    commands: Vec<PluginCommand>,
}

impl Plugin for ExternalPlugin {
    fn info(&self) -> PluginInfo {
        self.info.clone()
    }

    fn commands(&self) -> Vec<PluginCommand> {
        self.commands.clone()
    }
}

#[derive(Clone, Debug)]
struct ExternalResult {
    text: Option<String>,
    message: Option<String>,
}

fn plugin_slug(name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect();
    slug.trim_matches('-').to_string()
}

fn load_external_plugin(manifest_path: &Path) -> Option<ExternalPlugin> {
    let json = std::fs::read_to_string(manifest_path).ok()?;
    let manifest: ExternalPluginManifest = serde_json::from_str(&json).ok()?;
    let directory = manifest_path.parent()?;
    let slug = plugin_slug(&manifest.name);

    let mut commands = Vec::new();
    for command in manifest.commands {
        let script = directory.join(&command.script);
        if !script.is_file() {
            continue;
        }
        commands.push(PluginCommand {
            id: format!("{slug}-{}", command.id),
            label: command.label,
            description: command.description,
            action: CommandAction::External {
                script,
                command: command.id,
            },
        });
    }

    if commands.is_empty() {
        return None;
    }

    Some(ExternalPlugin {
        info: PluginInfo {
            name: manifest.name,
            description: manifest.description,
            version: manifest.version,
        },
        commands,
    })
}

fn load_external_plugins() -> Vec<Box<dyn Plugin>> {
    let mut plugins: Vec<Box<dyn Plugin>> = Vec::new();

    for root in data_roots() {
        let directory = root.join("plugins");
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let manifest_path = if path.is_dir() {
                path.join("manifest.json")
            } else if path.extension().and_then(|extension| extension.to_str()) == Some("json") {
                path
            } else {
                continue;
            };
            if manifest_path.is_file()
                && let Some(plugin) = load_external_plugin(&manifest_path)
            {
                plugins.push(Box::new(plugin));
            }
        }
    }

    plugins
}

fn load_plugins() -> Vec<Box<dyn Plugin>> {
    let mut plugins: Vec<Box<dyn Plugin>> = vec![
        Box::new(WordCountPlugin),
        Box::new(TransformPlugin),
        Box::new(LineToolsPlugin),
        Box::new(DataToolsPlugin),
        Box::new(InsertToolsPlugin),
        Box::new(CaseToolsPlugin),
        Box::new(TextToolsPlugin),
        Box::new(NumberToolsPlugin),
        Box::new(CodeToolsPlugin),
        Box::new(GeneratorPlugin),
        Box::new(MarkdownToolsPlugin),
        Box::new(PathToolsPlugin),
    ];
    plugins.extend(load_external_plugins());
    plugins
}

fn execute_external(script: &Path, payload: &serde_json::Value) -> Result<ExternalResult, String> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let mut child = Command::new(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not start plugin {}: {error}", script.display()))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(payload.to_string().as_bytes())
            .map_err(|error| format!("Could not send input to plugin: {error}"))?;
    }

    let started = Instant::now();
    loop {
        match child.try_wait().map_err(|error| error.to_string())? {
            Some(_) => break,
            None if started.elapsed() > Duration::from_secs(10) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("Plugin timed out after 10 seconds".to_string());
            }
            None => std::thread::sleep(Duration::from_millis(25)),
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "Plugin exited with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("Plugin returned invalid JSON: {error}"))?;

    if let Some(error) = parsed.get("error").and_then(|value| value.as_str()) {
        return Err(error.to_string());
    }

    Ok(ExternalResult {
        text: parsed
            .get("text")
            .and_then(|value| value.as_str())
            .map(str::to_string),
        message: parsed
            .get("message")
            .and_then(|value| value.as_str())
            .map(str::to_string),
    })
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    font: Option<String>,
    font_size: u32,
    word_wrap: bool,
    line_numbers: bool,
    tab_width: u32,
    dark_mode: bool,
    highlight_current_line: bool,
    show_right_margin: bool,
    auto_indent: bool,
    insert_spaces: bool,
    autosave: bool,
    autosave_interval: u32,
    style_scheme: Option<String>,
    disabled_plugins: Vec<String>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            font: None,
            font_size: 11,
            word_wrap: true,
            line_numbers: false,
            tab_width: 4,
            dark_mode: false,
            highlight_current_line: true,
            show_right_margin: false,
            auto_indent: true,
            insert_spaces: true,
            autosave: true,
            autosave_interval: 30,
            style_scheme: None,
            disabled_plugins: Vec::new(),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct PersistedState {
    #[serde(default)]
    recent: Vec<PathBuf>,
    #[serde(default)]
    session: Vec<PathBuf>,
    #[serde(default)]
    active: Option<PathBuf>,
    #[serde(default)]
    preferences: Preferences,
}

struct AppModel {
    window: Option<gtk::ApplicationWindow>,
    notebook: Option<gtk::Notebook>,
    recent_list: Option<gtk::ListBox>,
    docs: Vec<Document>,
    next_id: DocId,
    active: Option<DocId>,
    recent: Vec<PathBuf>,
    dirty: Rc<Cell<bool>>,
    pending_after_save: Option<AfterSave>,
    cursor_status: String,
    encoding_status: String,
    eol_status: String,
    path_status: String,
    search_bar: Option<gtk::Revealer>,
    search_entry: Option<gtk::SearchEntry>,
    replace_entry: Option<gtk::SearchEntry>,
    search_text: String,
    replace_text: String,
    case_sensitive: bool,
    regex_enabled: bool,
    preferences: Preferences,
    prefs_window: Option<gtk::Window>,
    css_provider: Option<gtk::CssProvider>,
    autosave_source: Option<gtk::glib::SourceId>,
    plugins: Vec<Box<dyn Plugin>>,
    menu_bar: Option<gtk::PopoverMenuBar>,
    languages: Vec<sourceview5::Language>,
    language_dropdown: Option<gtk::DropDown>,
    syncing_language: bool,
    dialog_open: bool,
}

impl AppModel {
    fn doc_index(&self, id: DocId) -> Option<usize> {
        self.docs.iter().position(|doc| doc.id == id)
    }

    fn active_doc(&self) -> Option<&Document> {
        let id = self.active?;
        self.docs.iter().find(|doc| doc.id == id)
    }

    fn window_title(&self) -> String {
        match self.active_doc() {
            Some(doc) => format!("{} - rustpad", doc.tab_text()),
            None => "rustpad".to_string(),
        }
    }

    fn current_page_doc_id(&self) -> Option<DocId> {
        let notebook = self.notebook.as_ref()?;
        let page = notebook.current_page()?;
        self.docs
            .iter()
            .find(|doc| notebook.page_num(&doc.scrolled) == Some(page))
            .map(|doc| doc.id)
    }

    fn refresh_dirty(&self) {
        self.dirty
            .set(self.docs.iter().any(|document| document.modified));
    }

    fn update_status(&mut self) {
        let (encoding, eol, path) = match self.active_doc() {
            Some(document) => (
                document.encoding.name().to_string(),
                document.line_ending.label().to_string(),
                document
                    .path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "Untitled".to_string()),
            ),
            None => (String::new(), String::new(), String::new()),
        };

        self.encoding_status = encoding;
        self.eol_status = eol;
        self.path_status = path;
    }

    fn update_cursor_status(&mut self) {
        if let Some(document) = self.active_doc() {
            let iter = document
                .buffer
                .iter_at_offset(document.buffer.cursor_position());
            self.cursor_status = format!("Ln {}, Col {}", iter.line() + 1, iter.line_offset() + 1);
        } else {
            self.cursor_status.clear();
        }
    }

    fn sync_language_dropdown(&mut self) {
        let Some(dropdown) = self.language_dropdown.clone() else {
            return;
        };

        let selected = self
            .active_doc()
            .and_then(|document| document.buffer.language())
            .and_then(|language| {
                self.languages
                    .iter()
                    .position(|candidate| candidate.id() == language.id())
            })
            .map(|index| index as u32 + 1)
            .unwrap_or(0);

        self.syncing_language = true;
        dropdown.set_selected(selected);
        self.syncing_language = false;
    }

    fn update_tab_label(&self, id: DocId) {
        if let Some(doc) = self.docs.iter().find(|doc| doc.id == id) {
            doc.tab_label.set_text(&doc.tab_text());
        }
    }

    fn focus_doc(&mut self, id: DocId) {
        let page = self.docs.iter().find(|doc| doc.id == id).and_then(|doc| {
            self.notebook
                .as_ref()
                .and_then(|notebook| notebook.page_num(&doc.scrolled))
        });

        if let (Some(notebook), Some(page)) = (&self.notebook, page) {
            notebook.set_current_page(Some(page));
        }
        self.active = Some(id);
        self.update_status();
        self.update_cursor_status();
        self.sync_language_dropdown();
        self.persist_state();
    }

    fn create_document(
        &mut self,
        path: Option<PathBuf>,
        decoded: DecodedText,
        sender: &ComponentSender<Self>,
    ) -> DocId {
        let id = self.next_id;
        self.next_id += 1;

        let buffer = sourceview5::Buffer::new(None);
        buffer.set_text(&decoded.text);
        buffer.set_modified(false);

        if let Some(path) = &path
            && let Some(language) =
                sourceview5::LanguageManager::default().guess_language(Some(path), None)
        {
            buffer.set_language(Some(&language));
        }

        let scheme = self.current_style_scheme();
        buffer.set_style_scheme(scheme.as_ref());

        let view = sourceview5::View::new();
        view.set_buffer(Some(&buffer));
        view.set_monospace(true);
        self.apply_view_preferences(&view);

        let scrolled = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&view)
            .build();

        let close_button = gtk::Button::with_label("\u{00d7}");
        close_button.set_has_frame(false);
        close_button.add_css_class("flat");
        close_button.set_size_request(14, 14);
        close_button.set_tooltip_text(Some("Close tab"));

        let tab_label = gtk::Label::new(None);
        tab_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        tab_label.set_max_width_chars(20);

        let tab_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        tab_box.append(&tab_label);
        tab_box.append(&close_button);

        let sender_modified = sender.clone();
        buffer.connect_modified_changed(move |_| {
            sender_modified.input(AppMsg::ModifiedChanged(id));
        });

        let sender_cursor = sender.clone();
        buffer.connect_cursor_position_notify(move |_| {
            sender_cursor.input(AppMsg::CursorMoved(id));
        });

        let sender_close = sender.clone();
        close_button.connect_clicked(move |_| {
            sender_close.input(AppMsg::CloseTab(id));
        });

        let document = Document {
            id,
            path,
            buffer,
            view,
            scrolled,
            tab_label,
            modified: false,
            encoding: decoded.encoding,
            bom: decoded.bom,
            line_ending: decoded.line_ending,
        };

        if let Some(notebook) = &self.notebook {
            let page = notebook.append_page(&document.scrolled, Some(&tab_box));
            notebook.set_current_page(Some(page));
            document.view.grab_focus();
        }

        self.docs.push(document);
        self.active = Some(id);
        self.update_tab_label(id);
        self.update_status();
        self.update_cursor_status();
        self.sync_language_dropdown();
        self.persist_state();
        id
    }

    fn remove_document(&mut self, id: DocId) {
        let Some(index) = self.doc_index(id) else {
            return;
        };
        let document = self.docs.remove(index);

        if let Some(notebook) = &self.notebook
            && let Some(page) = notebook.page_num(&document.scrolled)
        {
            notebook.remove_page(Some(page));
        }

        if self.active == Some(id) {
            self.active = self.current_page_doc_id();
        }

        self.update_status();
        self.update_cursor_status();
        self.refresh_dirty();
        self.persist_state();
    }

    fn open_path(&mut self, path: PathBuf, sender: &ComponentSender<Self>) {
        if let Some(doc) = self
            .docs
            .iter()
            .find(|doc| doc.path.as_deref() == Some(path.as_path()))
        {
            let id = doc.id;
            self.focus_doc(id);
            return;
        }

        match std::fs::read(&path) {
            Ok(bytes) => {
                let decoded = decode_bytes(&bytes);
                self.create_document(Some(path.clone()), decoded, sender);
                self.add_recent(path, sender);
            }
            Err(error) => sender.input(AppMsg::Error(format!(
                "Reading {} failed: {error}",
                path.display()
            ))),
        }
    }

    fn add_recent(&mut self, path: PathBuf, sender: &ComponentSender<Self>) {
        self.recent.retain(|entry| entry != &path);
        self.recent.insert(0, path);
        self.recent.truncate(10);
        self.rebuild_recent(sender);
        self.persist_state();
    }

    fn rebuild_recent(&self, sender: &ComponentSender<Self>) {
        let Some(list) = &self.recent_list else {
            return;
        };

        while let Some(child) = list.first_child() {
            list.remove(&child);
        }

        for path in &self.recent {
            let label = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());

            let button = gtk::Button::with_label(&label);
            button.set_halign(gtk::Align::Start);
            button.set_tooltip_text(Some(&path.display().to_string()));
            button.add_css_class("flat");

            let sender = sender.clone();
            let path = path.clone();
            button.connect_clicked(move |_| sender.input(AppMsg::OpenPath(path.clone())));

            list.append(&button);
        }
    }

    fn save_to(&mut self, id: DocId, path: &Path, sender: &ComponentSender<Self>) {
        let Some(index) = self.doc_index(id) else {
            return;
        };
        let bytes = match encode_document(&self.docs[index]) {
            Ok(bytes) => bytes,
            Err(error) => {
                sender.input(AppMsg::Error(error));
                return;
            }
        };

        match save_atomic(path, &bytes) {
            Ok(()) => {
                self.docs[index].path = Some(path.to_path_buf());
                self.docs[index].buffer.set_modified(false);
                self.docs[index].modified = false;
                self.update_tab_label(id);
                self.refresh_dirty();
                self.add_recent(path.to_path_buf(), sender);

                match self.pending_after_save.take() {
                    Some(AfterSave::CloseTab(close_id)) => self.remove_document(close_id),
                    Some(AfterSave::Quit) => self.destroy_window_soon(),
                    None => {}
                }
            }
            Err(error) => sender.input(AppMsg::Error(format!(
                "Saving {} failed: {error}",
                path.display()
            ))),
        }
    }

    fn save_to_quiet(&mut self, id: DocId, path: &Path) -> bool {
        let Some(index) = self.doc_index(id) else {
            return true;
        };
        let bytes = match encode_document(&self.docs[index]) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.show_error(&error);
                return false;
            }
        };

        match save_atomic(path, &bytes) {
            Ok(()) => {
                self.docs[index].path = Some(path.to_path_buf());
                self.docs[index].buffer.set_modified(false);
                self.docs[index].modified = false;
                self.update_tab_label(id);
                self.refresh_dirty();
                true
            }
            Err(error) => {
                self.show_error(&format!("Saving {} failed: {error}", path.display()));
                false
            }
        }
    }

    fn save_as(&self, id: DocId, sender: &ComponentSender<Self>) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let Some(document) = self.docs.iter().find(|doc| doc.id == id) else {
            return;
        };

        let dialog = gtk::FileDialog::new();
        dialog.set_title("Save as");
        if let Some(name) = document
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
        {
            dialog.set_initial_name(Some(&name));
        }

        let sender = sender.clone();
        dialog.save(
            Some(&window),
            None::<&gtk::gio::Cancellable>,
            move |result| match result {
                Ok(file) => {
                    if let Some(path) = file.path() {
                        sender.input(AppMsg::SaveFile(id, path));
                    }
                }
                Err(_) => sender.input(AppMsg::SaveCanceled),
            },
        );
    }

    fn open_dialog(&self, sender: &ComponentSender<Self>) {
        let Some(window) = self.window.clone() else {
            return;
        };

        let dialog = gtk::FileDialog::new();
        dialog.set_title("Open file");

        let sender = sender.clone();
        dialog.open(
            Some(&window),
            None::<&gtk::gio::Cancellable>,
            move |result| {
                if let Ok(file) = result
                    && let Some(path) = file.path()
                {
                    sender.input(AppMsg::OpenPath(path));
                }
            },
        );
    }

    fn destroy_window_soon(&self) {
        if let Some(window) = self.window.clone() {
            gtk::glib::idle_add_local_once(move || window.destroy());
        }
    }

    fn show_error(&self, message: &str) {
        let dialog = gtk::AlertDialog::builder()
            .message("rustpad could not complete that action")
            .detail(message)
            .build();
        dialog.show(self.window.as_ref());
    }

    fn confirm_quit(&mut self, sender: &ComponentSender<Self>) {
        let modified: Vec<DocId> = self
            .docs
            .iter()
            .filter(|doc| doc.modified)
            .map(|doc| doc.id)
            .collect();

        if modified.is_empty() {
            if let Some(window) = &self.window {
                window.close();
            }
            return;
        }

        if self.dialog_open {
            return;
        }
        self.dialog_open = true;

        let multiple = modified.len() > 1;
        let dialog = gtk::AlertDialog::builder()
            .message("Close without saving?")
            .detail(if multiple {
                format!("{} documents have unsaved changes.", modified.len())
            } else {
                "This document has unsaved changes.".to_string()
            })
            .buttons([
                "Cancel",
                "Discard",
                if multiple { "Save All" } else { "Save" },
            ])
            .cancel_button(0)
            .default_button(0)
            .modal(true)
            .build();

        let sender = sender.clone();
        dialog.choose(
            self.window.as_ref(),
            None::<&gtk::gio::Cancellable>,
            move |result| {
                sender.input(AppMsg::DialogFinished);
                match result {
                    Ok(1) => sender.input(AppMsg::DiscardAllAndClose),
                    Ok(2) => {
                        if multiple {
                            sender.input(AppMsg::SaveAllAndClose);
                        } else {
                            sender.input(AppMsg::SaveActiveAndQuit);
                        }
                    }
                    _ => {}
                }
            },
        );
    }

    fn confirm_close_tab(&mut self, id: DocId, sender: &ComponentSender<Self>) {
        let Some((modified, name)) = self
            .docs
            .iter()
            .find(|doc| doc.id == id)
            .map(|doc| (doc.modified, doc.display_name()))
        else {
            return;
        };
        if !modified {
            self.remove_document(id);
            return;
        }
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;

        let dialog = gtk::AlertDialog::builder()
            .message("Close without saving?")
            .detail(format!("{name} has unsaved changes."))
            .buttons(["Cancel", "Discard", "Save"])
            .cancel_button(0)
            .default_button(0)
            .modal(true)
            .build();

        let sender = sender.clone();
        dialog.choose(
            self.window.as_ref(),
            None::<&gtk::gio::Cancellable>,
            move |result| {
                sender.input(AppMsg::DialogFinished);
                match result {
                    Ok(1) => sender.input(AppMsg::CloseTabDiscard(id)),
                    Ok(2) => sender.input(AppMsg::CloseTabSave(id)),
                    _ => {}
                }
            },
        );
    }

    fn rebuild_menu(&self) {
        if let Some(menu_bar) = &self.menu_bar {
            menu_bar.set_menu_model(Some(&build_menu(
                &self.plugins,
                &self.preferences.disabled_plugins,
            )));
        }
    }

    fn apply_view_preferences(&self, view: &sourceview5::View) {
        view.set_wrap_mode(if self.preferences.word_wrap {
            gtk::WrapMode::Word
        } else {
            gtk::WrapMode::None
        });
        view.set_show_line_numbers(self.preferences.line_numbers);
        view.set_tab_width(self.preferences.tab_width);
        view.set_highlight_current_line(self.preferences.highlight_current_line);
        view.set_show_right_margin(self.preferences.show_right_margin);
        view.set_auto_indent(self.preferences.auto_indent);
        view.set_insert_spaces_instead_of_tabs(self.preferences.insert_spaces);
    }

    fn current_style_scheme(&self) -> Option<sourceview5::StyleScheme> {
        let manager = sourceview5::StyleSchemeManager::default();
        if let Some(id) = &self.preferences.style_scheme
            && let Some(scheme) = manager.scheme(id)
        {
            return Some(scheme);
        }
        manager
            .scheme(if self.preferences.dark_mode {
                "Adwaita-dark"
            } else {
                "Adwaita"
            })
            .or_else(|| manager.scheme("Adwaita"))
    }

    fn apply_preferences(&self) {
        for document in &self.docs {
            self.apply_view_preferences(&document.view);
        }

        if let Some(provider) = &self.css_provider {
            let family = self.preferences.font.as_deref().and_then(|font| {
                let description = gtk::pango::FontDescription::from_string(font);
                description
                    .family()
                    .map(|family| family.to_string().replace('"', ""))
            });
            let size = self.preferences.font_size.clamp(6, 48);
            let editor = match family {
                Some(family) => {
                    format!("textview {{ font-family: \"{family}\"; font-size: {size}pt; }}")
                }
                None => format!("textview {{ font-size: {size}pt; }}"),
            };
            let chrome = "notebook > header { min-height: 0; padding: 0; } \
                 notebook > header > tabs > tab { min-height: 0; padding: 0 3px; } \
                 notebook > header > tabs > tab label { font-size: 0.8em; padding: 0 1px; } \
                 notebook > header > tabs > tab button { min-width: 12px; min-height: 12px; padding: 0; }";
            provider.load_from_string(&format!("{editor} {chrome}"));
        }

        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_application_prefer_dark_theme(self.preferences.dark_mode);
        }

        let scheme = self.current_style_scheme();
        for document in &self.docs {
            document.buffer.set_style_scheme(scheme.as_ref());
        }
    }

    fn show_preferences(&mut self, sender: &ComponentSender<Self>) {
        if let Some(window) = &self.prefs_window {
            window.present();
            return;
        }
        let Some(parent) = self.window.clone() else {
            return;
        };

        let window = gtk::Window::builder()
            .title("rustpad preferences")
            .transient_for(&parent)
            .modal(true)
            .default_width(380)
            .default_height(620)
            .build();

        let container = gtk::Box::new(gtk::Orientation::Vertical, 10);
        container.set_margin_all(14);

        let font_label = gtk::Label::new(Some("Font"));
        font_label.set_halign(gtk::Align::Start);
        let font_button = gtk::FontDialogButton::new(None);
        font_button.set_level(gtk::FontLevel::Face);
        font_button.set_use_size(false);
        let font_description = self
            .preferences
            .font
            .as_deref()
            .map(gtk::pango::FontDescription::from_string)
            .unwrap_or_else(|| gtk::pango::FontDescription::from_string("Monospace 12"));
        font_button.set_font_desc(&font_description);

        let sender_font = sender.clone();
        font_button.connect_font_desc_notify(move |button| {
            if let Some(description) = button.font_desc() {
                sender_font.input(AppMsg::SetFont(description.to_string()));
            }
        });

        let size_label = gtk::Label::new(Some("Font size"));
        size_label.set_halign(gtk::Align::Start);
        let size_spin = gtk::SpinButton::with_range(6.0, 48.0, 1.0);
        size_spin.set_value(self.preferences.font_size as f64);
        let sender_size = sender.clone();
        size_spin.connect_value_changed(move |spin| {
            sender_size.input(AppMsg::SetFontSize(spin.value() as u32));
        });

        let wrap = gtk::CheckButton::with_label("Word wrap");
        wrap.set_active(self.preferences.word_wrap);
        let sender_wrap = sender.clone();
        wrap.connect_toggled(move |button| {
            sender_wrap.input(AppMsg::SetWordWrap(button.is_active()));
        });

        let numbers = gtk::CheckButton::with_label("Show line numbers");
        numbers.set_active(self.preferences.line_numbers);
        let sender_numbers = sender.clone();
        numbers.connect_toggled(move |button| {
            sender_numbers.input(AppMsg::SetLineNumbers(button.is_active()));
        });

        let dark = gtk::CheckButton::with_label("Dark mode");
        dark.set_active(self.preferences.dark_mode);
        let sender_dark = sender.clone();
        dark.connect_toggled(move |button| {
            sender_dark.input(AppMsg::SetDarkMode(button.is_active()));
        });

        let scheme_manager = sourceview5::StyleSchemeManager::default();
        let mut scheme_ids: Vec<String> = scheme_manager
            .scheme_ids()
            .iter()
            .map(|id| id.to_string())
            .collect();
        scheme_ids.sort();

        let mut scheme_labels = vec!["Follow dark mode".to_string()];
        scheme_labels.extend(scheme_ids.iter().cloned());
        let scheme_label_refs: Vec<&str> =
            scheme_labels.iter().map(|label| label.as_str()).collect();
        let scheme_dropdown = gtk::DropDown::from_strings(&scheme_label_refs);
        let selected_scheme = self
            .preferences
            .style_scheme
            .as_ref()
            .and_then(|id| scheme_ids.iter().position(|candidate| candidate == id))
            .map(|index| index as u32 + 1)
            .unwrap_or(0);
        scheme_dropdown.set_selected(selected_scheme);

        let scheme_choices: Vec<Option<String>> = std::iter::once(None)
            .chain(scheme_ids.into_iter().map(Some))
            .collect();
        let sender_scheme = sender.clone();
        scheme_dropdown.connect_selected_notify(move |dropdown| {
            let choice = scheme_choices
                .get(dropdown.selected() as usize)
                .cloned()
                .flatten();
            sender_scheme.input(AppMsg::SetStyleScheme(choice));
        });

        let scheme_label = gtk::Label::new(Some("Color scheme"));
        scheme_label.set_halign(gtk::Align::Start);

        let highlight = gtk::CheckButton::with_label("Highlight current line");
        highlight.set_active(self.preferences.highlight_current_line);
        let sender_highlight = sender.clone();
        highlight.connect_toggled(move |button| {
            sender_highlight.input(AppMsg::SetHighlightCurrentLine(button.is_active()));
        });

        let margin = gtk::CheckButton::with_label("Show right margin");
        margin.set_active(self.preferences.show_right_margin);
        let sender_margin = sender.clone();
        margin.connect_toggled(move |button| {
            sender_margin.input(AppMsg::SetRightMargin(button.is_active()));
        });

        let auto_indent = gtk::CheckButton::with_label("Auto-indent");
        auto_indent.set_active(self.preferences.auto_indent);
        let sender_indent = sender.clone();
        auto_indent.connect_toggled(move |button| {
            sender_indent.input(AppMsg::SetAutoIndent(button.is_active()));
        });

        let spaces = gtk::CheckButton::with_label("Insert spaces instead of tabs");
        spaces.set_active(self.preferences.insert_spaces);
        let sender_spaces = sender.clone();
        spaces.connect_toggled(move |button| {
            sender_spaces.input(AppMsg::SetInsertSpaces(button.is_active()));
        });

        let autosave = gtk::CheckButton::with_label("Autosave");
        autosave.set_active(self.preferences.autosave);
        let sender_autosave = sender.clone();
        autosave.connect_toggled(move |button| {
            sender_autosave.input(AppMsg::SetAutosave(button.is_active()));
        });

        let autosave_label = gtk::Label::new(Some("Autosave interval (seconds)"));
        autosave_label.set_halign(gtk::Align::Start);
        let autosave_spin = gtk::SpinButton::with_range(5.0, 600.0, 5.0);
        autosave_spin.set_value(self.preferences.autosave_interval as f64);
        let sender_interval = sender.clone();
        autosave_spin.connect_value_changed(move |spin| {
            sender_interval.input(AppMsg::SetAutosaveInterval(spin.value() as u32));
        });

        let plugins_label = gtk::Label::new(Some("Plugins"));
        plugins_label.set_halign(gtk::Align::Start);
        let plugin_list = gtk::ListBox::new();
        plugin_list.set_selection_mode(gtk::SelectionMode::None);
        plugin_list.add_css_class("boxed-list");

        for plugin in &self.plugins {
            let info = plugin.info();
            let key = plugin_slug(&info.name);
            let check = gtk::CheckButton::with_label(&info.name);
            check.set_active(!self.preferences.disabled_plugins.contains(&key));
            check.set_margin_all(6);
            let commands = plugin
                .commands()
                .iter()
                .map(|command| command.label.clone())
                .collect::<Vec<_>>()
                .join(", ");
            check.set_tooltip_text(Some(&format!(
                "{}\nVersion {}\nCommands: {commands}",
                info.description, info.version
            )));

            let sender_plugin = sender.clone();
            check.connect_toggled(move |button| {
                sender_plugin.input(AppMsg::SetPluginEnabled(key.clone(), button.is_active()));
            });
            plugin_list.append(&check);
        }

        let tab_label = gtk::Label::new(Some("Tab width"));
        tab_label.set_halign(gtk::Align::Start);
        let tab_spin = gtk::SpinButton::with_range(1.0, 16.0, 1.0);
        tab_spin.set_value(self.preferences.tab_width as f64);
        let sender_tab = sender.clone();
        tab_spin.connect_value_changed(move |spin| {
            sender_tab.input(AppMsg::SetTabWidth(spin.value() as u32));
        });

        let close = gtk::Button::with_label("Close");
        let window_clone = window.clone();
        close.connect_clicked(move |_| window_clone.close());

        container.append(&font_label);
        container.append(&font_button);
        container.append(&size_label);
        container.append(&size_spin);
        container.append(&wrap);
        container.append(&numbers);
        container.append(&dark);
        container.append(&scheme_label);
        container.append(&scheme_dropdown);
        container.append(&highlight);
        container.append(&margin);
        container.append(&auto_indent);
        container.append(&spaces);
        container.append(&autosave);
        container.append(&autosave_label);
        container.append(&autosave_spin);
        container.append(&plugins_label);
        container.append(&plugin_list);
        container.append(&tab_label);
        container.append(&tab_spin);
        container.append(&close);
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&container)
            .build();
        window.set_child(Some(&scroller));

        let sender_closed = sender.clone();
        window.connect_close_request(move |_| {
            sender_closed.input(AppMsg::PreferencesClosed);
            gtk::glib::Propagation::Proceed
        });

        window.present();
        self.prefs_window = Some(window);
    }

    fn start_autosave(&mut self, sender: &ComponentSender<Self>) {
        if let Some(source) = self.autosave_source.take() {
            source.remove();
        }
        if !self.preferences.autosave {
            return;
        }

        let interval = self.preferences.autosave_interval.clamp(5, 600);
        let sender = sender.clone();
        let source = gtk::glib::timeout_add_seconds_local(interval, move || {
            sender.input(AppMsg::AutosaveTick);
            gtk::glib::ControlFlow::Continue
        });
        self.autosave_source = Some(source);
    }

    fn autosave(&mut self) {
        let targets: Vec<(DocId, PathBuf, Result<Vec<u8>, String>)> = self
            .docs
            .iter()
            .filter(|document| document.modified)
            .filter_map(|document| {
                let path = document.path.clone()?;
                Some((document.id, path, encode_document(document)))
            })
            .collect();

        let mut first_error = None;
        for (id, path, encoded) in targets {
            let result = encoded
                .and_then(|bytes| save_atomic(&path, &bytes).map_err(|error| error.to_string()));
            match result {
                Ok(()) => {
                    if let Some(index) = self.doc_index(id) {
                        self.docs[index].buffer.set_modified(false);
                        self.docs[index].modified = false;
                        self.update_tab_label(id);
                    }
                }
                Err(error) => {
                    if first_error.is_none() {
                        first_error =
                            Some(format!("Autosave of {} failed: {error}", path.display()));
                    }
                }
            }
        }

        self.refresh_dirty();
        if let Some(error) = first_error {
            self.show_error(&error);
        }
    }

    fn run_external_plugin(&self, script: &Path, command: &str, sender: &ComponentSender<Self>) {
        let Some(document) = self.active_doc() else {
            return;
        };
        let payload = serde_json::json!({
            "command": command,
            "path": document.path.as_ref(),
            "text": document.text(),
            "selection": document
                .buffer
                .selection_bounds()
                .map(|(start, end)| [start.offset(), end.offset()]),
        });

        let script = script.to_path_buf();
        let command = command.to_string();
        let sender = sender.clone();

        std::thread::spawn(move || {
            let result = execute_external(&script, &payload);
            sender.input(AppMsg::PluginResult {
                command_id: command,
                result,
            });
        });
    }

    fn print_document(&self) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let Some(document) = self.active_doc() else {
            return;
        };

        let operation = gtk::PrintOperation::new();
        operation.set_unit(gtk::Unit::Points);
        operation.set_show_progress(true);

        let compositor = sourceview5::PrintCompositor::new(&document.buffer);
        compositor.set_tab_width(document.view.tab_width());
        compositor.set_wrap_mode(document.view.wrap_mode());
        compositor.set_highlight_syntax(true);
        compositor.set_print_header(true);
        compositor.set_print_footer(true);
        compositor.set_header_font_name(Some("Sans 9"));
        compositor.set_footer_font_name(Some("Sans 8"));

        let begin_compositor = compositor.clone();
        operation.connect_begin_print(move |operation, context| {
            begin_compositor.paginate(context);
            operation.set_n_pages(begin_compositor.n_pages());
        });

        let draw_compositor = compositor.clone();
        operation.connect_draw_page(move |_, context, page| {
            draw_compositor.draw_page(context, page);
        });

        if let Err(error) = operation.run(gtk::PrintOperationAction::PrintDialog, Some(&window)) {
            let dialog = gtk::AlertDialog::builder()
                .message("Printing failed")
                .detail(error.to_string())
                .build();
            dialog.show(Some(&window));
        }
    }

    fn search_context(&self, wrap_around: bool) -> Option<sourceview5::SearchContext> {
        let document = self.active_doc()?;
        let settings = sourceview5::SearchSettings::builder()
            .search_text(self.search_text.clone())
            .case_sensitive(self.case_sensitive)
            .regex_enabled(self.regex_enabled)
            .wrap_around(wrap_around)
            .build();
        Some(sourceview5::SearchContext::new(
            &document.buffer,
            Some(&settings),
        ))
    }

    fn find(&mut self, backwards: bool) {
        if self.search_text.is_empty() {
            return;
        }
        let Some(context) = self.search_context(true) else {
            return;
        };
        let Some(document) = self.active_doc() else {
            return;
        };

        let insert = document.buffer.iter_at_mark(&document.buffer.get_insert());
        let found = if backwards {
            context.backward(&insert)
        } else {
            context.forward(&insert)
        };

        if let Some((start, end, _wrapped)) = found {
            document.buffer.select_range(&start, &end);
            document
                .view
                .scroll_to_iter(&mut start.clone(), 0.0, false, 0.0, 0.0);
        }
    }

    fn replace_one(&mut self) {
        if self.search_text.is_empty() {
            return;
        }
        let Some(context) = self.search_context(true) else {
            return;
        };
        let Some(document) = self.active_doc() else {
            return;
        };

        let insert = document.buffer.iter_at_mark(&document.buffer.get_insert());
        if let Some((mut start, mut end, _wrapped)) = context.forward(&insert) {
            let _ = context.replace(&mut start, &mut end, &self.replace_text);
            document
                .view
                .scroll_to_iter(&mut start, 0.0, false, 0.0, 0.0);
        }
    }

    fn replace_all(&mut self) {
        if self.search_text.is_empty() {
            return;
        }
        let Some(context) = self.search_context(false) else {
            return;
        };
        let Some(document) = self.active_doc() else {
            return;
        };

        let mut iter = document.buffer.start_iter();
        while let Some((mut start, mut end, _wrapped)) = context.forward(&iter) {
            let empty_match = start.offset() == end.offset();
            if context
                .replace(&mut start, &mut end, &self.replace_text)
                .is_err()
            {
                break;
            }
            iter = end;
            if empty_match && !iter.forward_char() {
                break;
            }
        }
    }

    fn persist_state(&self) {
        let state = PersistedState {
            recent: self.recent.clone(),
            session: self
                .docs
                .iter()
                .filter_map(|document| document.path.clone())
                .collect(),
            active: self.active_doc().and_then(|document| document.path.clone()),
            preferences: self.preferences.clone(),
        };

        let path = state_path();
        if let Some(directory) = path.parent()
            && std::fs::create_dir_all(directory).is_err()
        {
            return;
        }
        if let Ok(json) = serde_json::to_string_pretty(&state) {
            let _ = save_atomic(&path, json.as_bytes());
        }
    }
}

#[relm4::component]
impl SimpleComponent for AppModel {
    type Init = ();
    type Input = AppMsg;
    type Output = ();

    view! {
        main_window = gtk::ApplicationWindow {
            #[watch]
            set_title: Some(&model.window_title()),
            set_default_size: (1000, 700),

            connect_close_request[sender, dirty_shared] => move |_window| {
                if dirty_shared.get() {
                    sender.input(AppMsg::QuitRequested);
                    gtk::glib::Propagation::Stop
                } else {
                    gtk::glib::Propagation::Proceed
                }
            },

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 6,
                    set_margin_all: 6,

                    #[name(menu_container)]
                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_hexpand: true,
                    },

                    gtk::MenuButton {
                        set_label: "Recent",

                        #[wrap(Some)]
                        set_popover: popover = &gtk::Popover {
                            gtk::ScrolledWindow {
                                set_min_content_height: 200,
                                set_min_content_width: 420,

                                #[name(recent_list)]
                                gtk::ListBox {
                                    set_selection_mode: gtk::SelectionMode::None,
                                },
                            },
                        },
                    },
                },

                #[name(search_revealer)]
                gtk::Revealer {
                    set_reveal_child: false,
                    set_transition_type: gtk::RevealerTransitionType::SlideDown,
                    gtk::Box {
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 6,

                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 6,

                            #[name(search_entry)]
                            gtk::SearchEntry {
                                set_hexpand: true,
                                set_placeholder_text: Some("Find"),
                                connect_search_changed[sender] => move |entry| sender.input(AppMsg::SearchTextChanged(entry.text().to_string())),
                                connect_activate[sender] => move |_| sender.input(AppMsg::FindNext),
                            },

                            gtk::ToggleButton {
                                set_label: "Aa",
                                set_tooltip_text: Some("Match case"),
                                connect_toggled[sender] => move |button| sender.input(AppMsg::SetCaseSensitive(button.is_active())),
                            },

                            gtk::ToggleButton {
                                set_label: ".*",
                                set_tooltip_text: Some("Use regular expressions"),
                                connect_toggled[sender] => move |button| sender.input(AppMsg::SetRegex(button.is_active())),
                            },

                            gtk::Button {
                                set_label: "Prev",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::FindPrevious),
                            },

                            gtk::Button {
                                set_label: "Next",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::FindNext),
                            },

                            gtk::Button {
                                set_icon_name: "window-close-symbolic",
                                set_tooltip_text: Some("Close search"),
                                connect_clicked[sender] => move |_| sender.input(AppMsg::SearchClosed),
                            },
                        },

                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 6,

                            #[name(replace_entry)]
                            gtk::SearchEntry {
                                set_hexpand: true,
                                set_placeholder_text: Some("Replace"),
                                connect_search_changed[sender] => move |entry| sender.input(AppMsg::ReplaceTextChanged(entry.text().to_string())),
                            },

                            gtk::Button {
                                set_label: "Replace",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::ReplaceOne),
                            },

                            gtk::Button {
                                set_label: "Replace All",
                                connect_clicked[sender] => move |_| sender.input(AppMsg::ReplaceAll),
                            },
                        },
                    },
                },

                #[name(notebook)]
                gtk::Notebook {
                    set_vexpand: true,
                    set_scrollable: true,
                    connect_switch_page[sender] => move |_, _, _| sender.input(AppMsg::TabSwitched),
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 12,
                    set_margin_all: 4,

                    gtk::Label {
                        #[watch]
                        set_label: &model.cursor_status,
                    },

                    gtk::Label {
                        set_hexpand: true,
                        #[watch]
                        set_label: &model.path_status,
                    },

                    #[name(language_container)]
                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                    },

                    gtk::Label {
                        #[watch]
                        set_label: &model.encoding_status,
                    },

                    gtk::Label {
                        #[watch]
                        set_label: &model.eol_status,
                    },
                },
            },
        }
    }

    fn init(
        _init: Self::Init,
        _root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        register_data_paths();

        let dirty = Rc::new(Cell::new(false));
        let dirty_shared = dirty.clone();

        let mut model = AppModel {
            window: None,
            notebook: None,
            recent_list: None,
            docs: Vec::new(),
            next_id: 1,
            active: None,
            recent: Vec::new(),
            dirty,
            pending_after_save: None,
            cursor_status: String::new(),
            encoding_status: String::new(),
            eol_status: String::new(),
            path_status: String::new(),
            search_bar: None,
            search_entry: None,
            replace_entry: None,
            search_text: String::new(),
            replace_text: String::new(),
            case_sensitive: false,
            regex_enabled: false,
            preferences: Preferences::default(),
            prefs_window: None,
            css_provider: None,
            autosave_source: None,
            plugins: load_plugins(),
            menu_bar: None,
            languages: Vec::new(),
            language_dropdown: None,
            syncing_language: false,
            dialog_open: false,
        };

        let widgets = view_output!();

        model.window = Some(widgets.main_window.clone());
        model.notebook = Some(widgets.notebook.clone());
        model.recent_list = Some(widgets.recent_list.clone());
        model.search_bar = Some(widgets.search_revealer.clone());
        model.search_entry = Some(widgets.search_entry.clone());
        model.replace_entry = Some(widgets.replace_entry.clone());

        let language_manager = sourceview5::LanguageManager::default();
        let mut languages: Vec<sourceview5::Language> = language_manager
            .language_ids()
            .iter()
            .filter_map(|id| language_manager.language(id))
            .collect();
        languages.sort_by_key(|language| language.name().to_string());

        let mut language_names = vec!["Plain Text".to_string()];
        language_names.extend(languages.iter().map(|language| language.name().to_string()));
        let language_name_refs: Vec<&str> =
            language_names.iter().map(|name| name.as_str()).collect();
        let language_dropdown = gtk::DropDown::from_strings(&language_name_refs);
        language_dropdown.set_enable_search(true);
        language_dropdown.set_tooltip_text(Some("Syntax highlighting language"));

        let sender_language = sender.clone();
        language_dropdown.connect_selected_notify(move |dropdown| {
            sender_language.input(AppMsg::SetLanguage(dropdown.selected() as usize));
        });

        widgets.language_container.append(&language_dropdown);
        model.languages = languages;
        model.language_dropdown = Some(language_dropdown);

        let css_provider = gtk::CssProvider::new();
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &css_provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        model.css_provider = Some(css_provider);

        let state = load_state();
        model.preferences = state.preferences;
        model.recent = state.recent;
        model.rebuild_recent(&sender);

        for path in state.session {
            if path.is_file() {
                model.open_path(path, &sender);
            }
        }

        if model.docs.is_empty() {
            model.create_document(None, DecodedText::empty(), &sender);
        }

        if let Some(active) = state.active
            && let Some(document) = model
                .docs
                .iter()
                .find(|document| document.path.as_deref() == Some(active.as_path()))
        {
            let id = document.id;
            model.focus_doc(id);
        }

        model.apply_preferences();
        model.start_autosave(&sender);

        let menu_bar = gtk::PopoverMenuBar::from_model(Some(&build_menu(
            &model.plugins,
            &model.preferences.disabled_plugins,
        )));
        widgets.menu_container.append(&menu_bar);
        model.menu_bar = Some(menu_bar);
        install_action(&widgets.main_window, &sender, "new", AppMsg::NewTab);
        install_action(&widgets.main_window, &sender, "open", AppMsg::Open);
        install_action(&widgets.main_window, &sender, "save", AppMsg::Save);
        install_action(&widgets.main_window, &sender, "save-as", AppMsg::SaveAs);
        install_action(
            &widgets.main_window,
            &sender,
            "close-tab",
            AppMsg::CloseActiveTab,
        );
        install_action(&widgets.main_window, &sender, "quit", AppMsg::QuitRequested);
        install_action(&widgets.main_window, &sender, "undo", AppMsg::Undo);
        install_action(&widgets.main_window, &sender, "redo", AppMsg::Redo);
        install_action(&widgets.main_window, &sender, "cut", AppMsg::Cut);
        install_action(&widgets.main_window, &sender, "copy", AppMsg::Copy);
        install_action(&widgets.main_window, &sender, "paste", AppMsg::Paste);
        install_action(
            &widgets.main_window,
            &sender,
            "select-all",
            AppMsg::SelectAll,
        );
        install_action(&widgets.main_window, &sender, "find", AppMsg::OpenSearch);
        install_action(
            &widgets.main_window,
            &sender,
            "replace",
            AppMsg::OpenReplace,
        );
        install_action(
            &widgets.main_window,
            &sender,
            "toggle-line-numbers",
            AppMsg::ToggleLineNumbers,
        );
        install_action(
            &widgets.main_window,
            &sender,
            "toggle-word-wrap",
            AppMsg::ToggleWordWrap,
        );
        install_action(
            &widgets.main_window,
            &sender,
            "toggle-highlight-current-line",
            AppMsg::ToggleHighlightCurrentLine,
        );
        install_action(
            &widgets.main_window,
            &sender,
            "toggle-right-margin",
            AppMsg::ToggleRightMargin,
        );
        install_action(
            &widgets.main_window,
            &sender,
            "toggle-dark-mode",
            AppMsg::ToggleDarkMode,
        );
        install_action(&widgets.main_window, &sender, "zoom-in", AppMsg::ZoomIn);
        install_action(&widgets.main_window, &sender, "zoom-out", AppMsg::ZoomOut);
        install_action(
            &widgets.main_window,
            &sender,
            "zoom-reset",
            AppMsg::ZoomReset,
        );
        install_action(&widgets.main_window, &sender, "print", AppMsg::Print);
        install_action(
            &widgets.main_window,
            &sender,
            "fullscreen",
            AppMsg::ToggleFullscreen,
        );
        install_action(
            &widgets.main_window,
            &sender,
            "preferences",
            AppMsg::OpenPreferences,
        );
        install_action(&widgets.main_window, &sender, "about", AppMsg::About);

        for plugin in &model.plugins {
            for command in plugin.commands() {
                install_action(
                    &widgets.main_window,
                    &sender,
                    &format!("plugin-{}", command.id),
                    AppMsg::RunPlugin(command.id.to_string()),
                );
            }
        }

        let app = relm4::main_application();
        app.set_accels_for_action("win.new", &["<primary>n"]);
        app.set_accels_for_action("win.open", &["<primary>o"]);
        app.set_accels_for_action("win.save", &["<primary>s"]);
        app.set_accels_for_action("win.save-as", &["<primary><shift>s"]);
        app.set_accels_for_action("win.close-tab", &["<primary>w"]);
        app.set_accels_for_action("win.quit", &["<primary>q"]);
        app.set_accels_for_action("win.undo", &["<primary>z"]);
        app.set_accels_for_action("win.redo", &["<primary><shift>z"]);
        app.set_accels_for_action("win.cut", &["<primary>x"]);
        app.set_accels_for_action("win.copy", &["<primary>c"]);
        app.set_accels_for_action("win.paste", &["<primary>v"]);
        app.set_accels_for_action("win.select-all", &["<primary>a"]);
        app.set_accels_for_action("win.find", &["<primary>f"]);
        app.set_accels_for_action("win.replace", &["<primary>h"]);
        app.set_accels_for_action("win.zoom-in", &["<primary>plus", "<primary>equal"]);
        app.set_accels_for_action("win.zoom-out", &["<primary>minus"]);
        app.set_accels_for_action("win.zoom-reset", &["<primary>0"]);
        app.set_accels_for_action("win.print", &["<primary>p"]);
        app.set_accels_for_action("win.fullscreen", &["F11"]);
        app.set_accels_for_action("win.preferences", &["<primary>comma"]);

        let key_controller = gtk::EventControllerKey::new();
        let sender_keys = sender.clone();
        key_controller.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape {
                sender_keys.input(AppMsg::SearchClosed);
            }
            gtk::glib::Propagation::Proceed
        });
        widgets.main_window.add_controller(key_controller);

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            AppMsg::NewTab => {
                self.create_document(None, DecodedText::empty(), &sender);
            }
            AppMsg::Open => self.open_dialog(&sender),
            AppMsg::OpenPath(path) => self.open_path(path, &sender),
            AppMsg::Save => {
                if let Some(id) = self.active {
                    let path = self
                        .docs
                        .iter()
                        .find(|doc| doc.id == id)
                        .and_then(|doc| doc.path.clone());
                    if let Some(path) = path {
                        self.save_to(id, &path, &sender);
                    } else {
                        self.save_as(id, &sender);
                    }
                }
            }
            AppMsg::SaveAs => {
                if let Some(id) = self.active {
                    self.save_as(id, &sender);
                }
            }
            AppMsg::SaveFile(id, path) => self.save_to(id, &path, &sender),
            AppMsg::SaveCanceled => self.pending_after_save = None,
            AppMsg::ModifiedChanged(id) => {
                if let Some(index) = self.doc_index(id) {
                    self.docs[index].modified = self.docs[index].buffer.is_modified();
                }
                self.update_tab_label(id);
                self.refresh_dirty();
            }
            AppMsg::CursorMoved(id) => {
                if self.active == Some(id) {
                    self.update_cursor_status();
                }
            }
            AppMsg::TabSwitched => {
                self.active = self.current_page_doc_id();
                self.update_status();
                self.update_cursor_status();
                self.sync_language_dropdown();
                self.persist_state();
            }
            AppMsg::CloseTab(id) => self.confirm_close_tab(id, &sender),
            AppMsg::CloseActiveTab => {
                if let Some(active) = self.active {
                    self.confirm_close_tab(active, &sender);
                }
            }
            AppMsg::CloseTabDiscard(id) => self.remove_document(id),
            AppMsg::CloseTabSave(id) => {
                self.pending_after_save = Some(AfterSave::CloseTab(id));
                let path = self
                    .docs
                    .iter()
                    .find(|doc| doc.id == id)
                    .and_then(|doc| doc.path.clone());
                if let Some(path) = path {
                    self.save_to(id, &path, &sender);
                } else {
                    self.save_as(id, &sender);
                }
            }
            AppMsg::QuitRequested => self.confirm_quit(&sender),
            AppMsg::DiscardAllAndClose => {
                self.dirty.set(false);
                self.destroy_window_soon();
            }
            AppMsg::SaveAllAndClose => {
                if self
                    .docs
                    .iter()
                    .any(|document| document.modified && document.path.is_none())
                {
                    self.show_error("Save the untitled documents first, then quit again.");
                } else {
                    let targets: Vec<(DocId, PathBuf)> = self
                        .docs
                        .iter()
                        .filter(|document| document.modified)
                        .filter_map(|document| {
                            document.path.clone().map(|path| (document.id, path))
                        })
                        .collect();

                    let mut failed = false;
                    for (id, path) in targets {
                        if !self.save_to_quiet(id, &path) {
                            failed = true;
                            break;
                        }
                    }

                    if !failed && let Some(window) = &self.window {
                        window.close();
                    }
                }
            }
            AppMsg::SaveActiveAndQuit => {
                if let Some(id) = self.active {
                    self.pending_after_save = Some(AfterSave::Quit);
                    let path = self
                        .docs
                        .iter()
                        .find(|doc| doc.id == id)
                        .and_then(|doc| doc.path.clone());
                    if let Some(path) = path {
                        self.save_to(id, &path, &sender);
                    } else {
                        self.save_as(id, &sender);
                    }
                }
            }
            AppMsg::OpenSearch => {
                if let Some(bar) = &self.search_bar {
                    bar.set_reveal_child(true);
                }
                if let Some(entry) = &self.search_entry {
                    entry.grab_focus();
                }
            }
            AppMsg::OpenReplace => {
                if let Some(bar) = &self.search_bar {
                    bar.set_reveal_child(true);
                }
                if let Some(entry) = &self.replace_entry {
                    entry.grab_focus();
                }
            }
            AppMsg::SearchClosed => {
                if let Some(bar) = &self.search_bar {
                    bar.set_reveal_child(false);
                }
                if let Some(document) = self.active_doc() {
                    document.view.grab_focus();
                }
            }
            AppMsg::SearchTextChanged(text) => self.search_text = text,
            AppMsg::ReplaceTextChanged(text) => self.replace_text = text,
            AppMsg::SetCaseSensitive(value) => self.case_sensitive = value,
            AppMsg::SetRegex(value) => self.regex_enabled = value,
            AppMsg::FindNext => self.find(false),
            AppMsg::FindPrevious => self.find(true),
            AppMsg::ReplaceOne => self.replace_one(),
            AppMsg::ReplaceAll => self.replace_all(),
            AppMsg::OpenPreferences => self.show_preferences(&sender),
            AppMsg::PreferencesClosed => self.prefs_window = None,
            AppMsg::SetFont(font) => {
                self.preferences.font = Some(font);
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::SetFontSize(size) => {
                self.preferences.font_size = size;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::SetWordWrap(value) => {
                self.preferences.word_wrap = value;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::SetLineNumbers(value) => {
                self.preferences.line_numbers = value;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::SetTabWidth(value) => {
                self.preferences.tab_width = value;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::SetDarkMode(value) => {
                self.preferences.dark_mode = value;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::ToggleLineNumbers => {
                self.preferences.line_numbers = !self.preferences.line_numbers;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::ToggleWordWrap => {
                self.preferences.word_wrap = !self.preferences.word_wrap;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::ToggleHighlightCurrentLine => {
                self.preferences.highlight_current_line = !self.preferences.highlight_current_line;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::ToggleRightMargin => {
                self.preferences.show_right_margin = !self.preferences.show_right_margin;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::ToggleDarkMode => {
                self.preferences.dark_mode = !self.preferences.dark_mode;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::SetHighlightCurrentLine(value) => {
                self.preferences.highlight_current_line = value;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::SetRightMargin(value) => {
                self.preferences.show_right_margin = value;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::SetAutoIndent(value) => {
                self.preferences.auto_indent = value;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::SetInsertSpaces(value) => {
                self.preferences.insert_spaces = value;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::SetAutosave(value) => {
                self.preferences.autosave = value;
                self.persist_state();
                self.start_autosave(&sender);
            }
            AppMsg::SetAutosaveInterval(value) => {
                self.preferences.autosave_interval = value;
                self.persist_state();
                self.start_autosave(&sender);
            }
            AppMsg::AutosaveTick => self.autosave(),
            AppMsg::SetLanguage(index) => {
                if self.syncing_language {
                    return;
                }
                let Some(document) = self.active_doc() else {
                    return;
                };
                if index == 0 {
                    document.buffer.set_language(None::<&sourceview5::Language>);
                } else if let Some(language) = self.languages.get(index - 1) {
                    document.buffer.set_language(Some(language));
                }
            }
            AppMsg::SetStyleScheme(scheme) => {
                self.preferences.style_scheme = scheme;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::Undo => {
                if let Some(document) = self.active_doc() {
                    document.buffer.undo();
                }
            }
            AppMsg::Redo => {
                if let Some(document) = self.active_doc() {
                    document.buffer.redo();
                }
            }
            AppMsg::Cut => {
                if let Some(document) = self.active_doc() {
                    document
                        .buffer
                        .cut_clipboard(&document.view.clipboard(), true);
                }
            }
            AppMsg::Copy => {
                if let Some(document) = self.active_doc() {
                    document.buffer.copy_clipboard(&document.view.clipboard());
                }
            }
            AppMsg::Paste => {
                if let Some(document) = self.active_doc() {
                    document
                        .buffer
                        .paste_clipboard(&document.view.clipboard(), None, true);
                }
            }
            AppMsg::SelectAll => {
                if let Some(document) = self.active_doc() {
                    let start = document.buffer.start_iter();
                    let end = document.buffer.end_iter();
                    document.buffer.select_range(&start, &end);
                }
            }
            AppMsg::ZoomIn => {
                self.preferences.font_size = (self.preferences.font_size + 1).min(48);
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::ZoomOut => {
                self.preferences.font_size = self.preferences.font_size.saturating_sub(1).max(6);
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::ZoomReset => {
                self.preferences.font_size = 11;
                self.apply_preferences();
                self.persist_state();
            }
            AppMsg::Print => self.print_document(),
            AppMsg::ToggleFullscreen => {
                if let Some(window) = &self.window {
                    if window.is_fullscreen() {
                        window.unfullscreen();
                    } else {
                        window.fullscreen();
                    }
                }
            }
            AppMsg::RunPlugin(id) => {
                let Some((plugin_key, command)) = self.plugins.iter().find_map(|plugin| {
                    plugin
                        .commands()
                        .into_iter()
                        .find(|command| command.id == id)
                        .map(|command| (plugin_slug(&plugin.info().name), command))
                }) else {
                    return;
                };
                if self.preferences.disabled_plugins.contains(&plugin_key) {
                    return;
                }

                match command.action {
                    CommandAction::Builtin(run) => {
                        let Some(window) = self.window.clone() else {
                            return;
                        };
                        let Some(document) = self.active_doc() else {
                            return;
                        };
                        let context = PluginContext {
                            buffer: &document.buffer,
                            view: &document.view,
                            window: &window,
                            path: document.path.as_deref(),
                            sender: &sender,
                        };
                        run(&context);
                    }
                    CommandAction::External { script, command } => {
                        self.run_external_plugin(&script, &command, &sender);
                    }
                }
            }
            AppMsg::NewDocumentFromPlugin(text) => {
                self.create_document(
                    None,
                    DecodedText {
                        text,
                        encoding: encoding_rs::UTF_8,
                        bom: false,
                        line_ending: LineEnding::Lf,
                    },
                    &sender,
                );
            }
            AppMsg::PluginResult { command_id, result } => match result {
                Ok(external) => {
                    if let Some(text) = external.text
                        && let Some(document) = self.active_doc()
                    {
                        document.buffer.set_text(&text);
                    }
                    if let Some(message) = external.message {
                        let dialog = gtk::AlertDialog::builder()
                            .message(format!("Plugin: {command_id}"))
                            .detail(message)
                            .build();
                        dialog.show(self.window.as_ref());
                    }
                }
                Err(error) => self.show_error(&error),
            },
            AppMsg::About => {
                let plugins = self
                    .plugins
                    .iter()
                    .map(|plugin| {
                        let info = plugin.info();
                        let version = if info.version.is_empty() {
                            String::new()
                        } else {
                            format!(" {}", info.version)
                        };
                        let commands = plugin
                            .commands()
                            .iter()
                            .map(|command| {
                                if command.description.is_empty() {
                                    command.label.clone()
                                } else {
                                    format!("{} ({})", command.label, command.description)
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        format!(
                            "- {}{version}: {}\n  {commands}",
                            info.name, info.description
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");

                let dialog = gtk::AlertDialog::builder()
                    .message("rustpad")
                    .detail(format!(
                        "A GTK4 + GtkSourceView text editor written in Rust with Relm4.\n\nPlugins:\n{plugins}"
                    ))
                    .build();
                dialog.show(self.window.as_ref());
            }
            AppMsg::DialogFinished => self.dialog_open = false,
            AppMsg::SetPluginEnabled(key, enabled) => {
                if enabled {
                    self.preferences
                        .disabled_plugins
                        .retain(|entry| entry != &key);
                } else if !self.preferences.disabled_plugins.contains(&key) {
                    self.preferences.disabled_plugins.push(key);
                }
                self.rebuild_menu();
                self.persist_state();
            }
            AppMsg::Error(message) => self.show_error(&message),
        }
    }
}

fn build_menu(plugins: &[Box<dyn Plugin>], disabled: &[String]) -> gtk::gio::Menu {
    let menu = gtk::gio::Menu::new();

    let file = gtk::gio::Menu::new();
    file.append(Some("New Tab"), Some("win.new"));
    file.append(Some("Open…"), Some("win.open"));
    file.append(Some("Save"), Some("win.save"));
    file.append(Some("Save As…"), Some("win.save-as"));
    file.append(Some("Close Tab"), Some("win.close-tab"));
    file.append(Some("Print…"), Some("win.print"));
    file.append(Some("Quit"), Some("win.quit"));
    menu.append_submenu(Some("File"), &file);

    let edit = gtk::gio::Menu::new();
    edit.append(Some("Undo"), Some("win.undo"));
    edit.append(Some("Redo"), Some("win.redo"));
    edit.append(Some("Cut"), Some("win.cut"));
    edit.append(Some("Copy"), Some("win.copy"));
    edit.append(Some("Paste"), Some("win.paste"));
    edit.append(Some("Select All"), Some("win.select-all"));
    menu.append_submenu(Some("Edit"), &edit);

    let search = gtk::gio::Menu::new();
    search.append(Some("Find…"), Some("win.find"));
    search.append(Some("Replace…"), Some("win.replace"));
    menu.append_submenu(Some("Search"), &search);

    let view = gtk::gio::Menu::new();
    view.append(Some("Toggle Line Numbers"), Some("win.toggle-line-numbers"));
    view.append(Some("Toggle Word Wrap"), Some("win.toggle-word-wrap"));
    view.append(
        Some("Toggle Highlight Current Line"),
        Some("win.toggle-highlight-current-line"),
    );
    view.append(Some("Toggle Right Margin"), Some("win.toggle-right-margin"));
    view.append(Some("Toggle Dark Mode"), Some("win.toggle-dark-mode"));
    view.append(Some("Zoom In"), Some("win.zoom-in"));
    view.append(Some("Zoom Out"), Some("win.zoom-out"));
    view.append(Some("Reset Zoom"), Some("win.zoom-reset"));
    view.append(Some("Fullscreen"), Some("win.fullscreen"));
    view.append(Some("Preferences"), Some("win.preferences"));
    menu.append_submenu(Some("View"), &view);

    let tools = gtk::gio::Menu::new();
    for plugin in plugins {
        let info = plugin.info();
        if disabled.contains(&plugin_slug(&info.name)) {
            continue;
        }
        let submenu = gtk::gio::Menu::new();
        for command in plugin.commands() {
            submenu.append(
                Some(&command.label),
                Some(&format!("win.plugin-{}", command.id)),
            );
        }
        tools.append_submenu(Some(&info.name), &submenu);
    }
    menu.append_submenu(Some("Tools"), &tools);

    let help = gtk::gio::Menu::new();
    help.append(Some("About rustpad"), Some("win.about"));
    menu.append_submenu(Some("Help"), &help);

    menu
}

fn install_action(
    window: &gtk::ApplicationWindow,
    sender: &ComponentSender<AppModel>,
    name: &str,
    message: AppMsg,
) {
    let action = gtk::gio::SimpleAction::new(name, None);
    let sender = sender.clone();
    action.connect_activate(move |_, _| sender.input(message.clone()));
    window.add_action(&action);
}

fn state_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("rustpad").join("state.json")
}

fn load_state() -> PersistedState {
    std::fs::read_to_string(state_path())
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

fn decode_bytes(bytes: &[u8]) -> DecodedText {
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

fn bom_bytes(encoding: &'static Encoding) -> &'static [u8] {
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

fn encode_document(document: &Document) -> Result<Vec<u8>, String> {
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

fn save_atomic(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let directory = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "untitled".to_string());
    let temporary = directory.join(format!(".{file_name}.tmp-{}", std::process::id()));

    {
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(contents)?;
        file.sync_all()?;
    }

    std::fs::rename(&temporary, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}

fn data_roots() -> Vec<PathBuf> {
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

fn register_data_paths() {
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

fn main() {
    if std::env::args().any(|argument| argument == "--check-data") {
        gtk::init().expect("GTK could not be initialized");
        register_data_paths();
        println!(
            "languages: {}",
            sourceview5::LanguageManager::default().language_ids().len()
        );
        println!(
            "schemes: {}",
            sourceview5::StyleSchemeManager::default()
                .scheme_ids()
                .len()
        );
        println!("external plugins: {}", load_external_plugins().len());
        println!("plugins total: {}", load_plugins().len());
        return;
    }

    let app = RelmApp::new("io.github.rustpad");
    app.run::<AppModel>(());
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

    #[test]
    fn saves_atomically_and_replaces_contents() {
        let directory = std::env::temp_dir().join(format!("rustpad-test-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("note.txt");

        save_atomic(&path, b"first").unwrap();
        save_atomic(&path, b"second").unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn state_round_trips_through_json() {
        let state = PersistedState {
            recent: vec![PathBuf::from("/tmp/a.txt")],
            session: vec![PathBuf::from("/tmp/b.txt")],
            active: Some(PathBuf::from("/tmp/b.txt")),
            preferences: Preferences::default(),
        };
        let json = serde_json::to_string(&state).unwrap();
        let parsed: PersistedState = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.recent, state.recent);
        assert_eq!(parsed.session, state.session);
        assert_eq!(parsed.active, state.active);
    }

    #[test]
    fn splits_words_for_case_conversion() {
        assert_eq!(
            split_words("helloWorld foo-bar"),
            vec!["hello", "World", "foo", "bar"]
        );
    }

    #[test]
    fn url_encoding_round_trips() {
        let encoded = url_encode_text("a b&c");
        assert_eq!(encoded, "a%20b%26c");
        assert_eq!(url_decode_text(&encoded), "a b&c");
    }

    #[test]
    fn shifts_standalone_numbers_only() {
        assert_eq!(shift_numbers("v1 and 41", 1), "v1 and 42");
    }

    #[test]
    fn loads_external_plugin_manifest() {
        let directory =
            std::env::temp_dir().join(format!("rustpad-manifest-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("command.sh"), "#!/bin/sh\n").unwrap();
        std::fs::write(
            directory.join("manifest.json"),
            r#"{ "name": "Demo Plugin", "commands": [ { "id": "go", "label": "Go", "script": "command.sh" } ] }"#,
        )
        .unwrap();

        let plugin =
            load_external_plugin(&directory.join("manifest.json")).expect("manifest should load");
        assert_eq!(plugin.info().name, "Demo Plugin");
        let commands = plugin.commands();
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].id, "demo-plugin-go");

        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn executes_external_plugin_protocol() {
        use std::os::unix::fs::PermissionsExt;

        let directory = std::env::temp_dir().join(format!("rustpad-plugin-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let script = directory.join("echo.sh");
        std::fs::write(&script, "#!/bin/sh\nprintf '{\"message\":\"ok\"}'\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let result = execute_external(&script, &serde_json::json!({ "text": "hi" })).unwrap();
        assert_eq!(result.message.as_deref(), Some("ok"));

        std::fs::remove_dir_all(&directory).unwrap();
    }
}
