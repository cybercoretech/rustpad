use std::io::Write as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use relm4::prelude::*;
use serde::Deserialize;
use sourceview5::prelude::*;

use crate::document::data_roots;
use crate::{AppModel, AppMsg};

pub(crate) struct PluginContext<'a> {
    pub(crate) buffer: &'a sourceview5::Buffer,
    pub(crate) view: &'a sourceview5::View,
    pub(crate) window: &'a gtk::ApplicationWindow,
    pub(crate) path: Option<&'a Path>,
    pub(crate) sender: &'a ComponentSender<AppModel>,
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
pub(crate) struct PluginInfo {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) version: String,
}

#[derive(Clone)]
pub(crate) enum CommandAction {
    Builtin(fn(&PluginContext)),
    External { script: PathBuf, command: String },
}

#[derive(Clone)]
pub(crate) struct PluginCommand {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) description: String,
    pub(crate) action: CommandAction,
}

pub(crate) trait Plugin {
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
pub(crate) struct ExternalResult {
    pub(crate) text: Option<String>,
    pub(crate) message: Option<String>,
}

pub(crate) fn plugin_slug(name: &str) -> String {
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

pub(crate) fn load_external_plugins() -> Vec<Box<dyn Plugin>> {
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

pub(crate) fn load_plugins() -> Vec<Box<dyn Plugin>> {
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

pub(crate) fn execute_external(
    script: &Path,
    payload: &serde_json::Value,
) -> Result<ExternalResult, String> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
