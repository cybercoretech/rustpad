# Plugins

rustpad has two plugin layers: compile-time Rust plugins and external script plugins.

## Built-in (compile-time) plugins

Implemented in `src/main.rs` against this interface:

```rust
trait Plugin {
    fn info(&self) -> PluginInfo;
    fn commands(&self) -> Vec<PluginCommand>;
}
```

Each command has an id, label, description, and a `CommandAction`:

- `Builtin(fn(&PluginContext))` for Rust code
- `External { script, command }` for script plugins

`PluginContext` exposes the active buffer, view, window, file path and component sender, plus helpers such as `text()`, `selected_text()`, `transform()`, `insert_at_cursor()`, `open_in_new_tab()` and `notify()`.

Register a new built-in plugin in `load_plugins()`.

Bundled built-ins:

| Plugin | Commands |
|---|---|
| Word Count | Count Words |
| Transform | Uppercase Selection, Lowercase Selection, Open Selection in New Tab |
| Line Tools | Sort Lines, Reverse Lines, Remove Duplicate Lines, Trim Trailing Whitespace |
| Data Tools | Format JSON, Minify JSON, Base64 Encode, Base64 Decode |
| Insert Tools | Insert Date and Time |
| Case Tools | snake_case, kebab-case, camelCase, PascalCase, Title Case |
| Text Tools | Remove Blank Lines, Collapse Spaces, Strip HTML Tags, URL Encode / Decode, HTML Escape / Unescape, Extract URLs / Emails |
| Number Tools | Sum Numbers, Increment Numbers, Decrement Numbers |
| Code Tools | Toggle // Comment, Duplicate Line, Delete Line, Join Lines, Indent, Unindent |
| Generators | Insert UUID, Insert Lorem Ipsum |
| Markdown Tools | Toggle Checkbox, Wrap in Code Fence |
| Path Tools | Insert File Path, Insert File Name |

### Enabling and disabling

Open **Preferences > Plugins** for a checklist of every discovered plugin (the same pattern gedit and Xed use). Unchecking a plugin removes its submenu from **Tools** immediately; the choice is stored in `state.json` under `disabled_plugins`. External plugins appear in the same checklist.

## External script plugins

External plugins are executables described by a JSON manifest. They are discovered in:

1. `$XDG_DATA_HOME/rustpad/plugins` (default `~/.local/share/rustpad/plugins`)
2. `/usr/share/rustpad/plugins`
3. the repository's `data/plugins` directory in development builds

A manifest can be a `.json` file directly in the plugins directory, or a subdirectory containing `manifest.json` (the recommended layout, so scripts stay together).

### Manifest

```json
{
  "name": "Shout",
  "description": "Example external plugin",
  "version": "1.0",
  "commands": [
    {
      "id": "shout",
      "label": "Shout Document",
      "description": "Uppercase the whole document",
      "script": "shout.py"
    }
  ]
}
```

`script` is resolved relative to the manifest directory and must be executable.

### Protocol

rustpad spawns the script and writes one JSON request to stdin:

```json
{
  "command": "shout",
  "path": "/home/user/notes.txt",
  "text": "the full document text",
  "selection": [10, 25]
}
```

`path` may be null for an untitled document, and `selection` is null when nothing is selected.

The script must write exactly one JSON object to stdout and exit 0:

```json
{ "text": "replacement for the whole document", "message": "shown to the user" }
```

Both fields are optional. `{ "message": "..." }` shows a notification without changing the buffer. `{ "error": "..." }` or a non-zero exit reports an error.

### Running and limits

- Plugins run on a worker thread, so the UI is not blocked.
- The timeout is 10 seconds; the process is killed after that.
- Output is read after the process exits, so keep stdout small.

### Example

```bash
mkdir -p ~/.local/share/rustpad/plugins
cp -r examples/plugins/shout ~/.local/share/rustpad/plugins/
chmod +x ~/.local/share/rustpad/plugins/shout/shout.py
```

Restart rustpad: **Tools > Shout > Shout Document** now uppercases the document.

### Security

External plugins run as your user with your permissions. Install only scripts you trust.
