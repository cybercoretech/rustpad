# 📝 rustpad

A fast, native text editor written in **Rust** with **GTK4**, **GtkSourceView 5** and **Relm4** â€” inspired by [Mousepad](https://gitlab.xfce.org/apps/mousepad) and [Xed](https://github.com/linuxmint/xed).

rustpad is a small, hackable editor: tabbed documents, syntax highlighting, color schemes, multiple encodings, search & replace, printing, autosave and a compile-time plugin registry.

## 📸 Screenshots

| Light | Dark |
|---|---|
| ![rustpad light](docs/screenshots/rustpad-light.png) | ![rustpad-dark](docs/screenshots/rustpad-dark.png) |

## ✨ Features

### 📂 Files & documents
- Tabbed editing with per-tab dirty state
- Session restore and recent-files menu
- Atomic saves (temp file + fsync + rename)
- Configurable autosave for documents with a path
- Encoding detection and preservation: UTF-8, UTF-16 (LE/BE via BOM), Windows-1252 fallback
- BOM preservation and line-ending detection/normalization (LF, CRLF, CR)
- Print support with syntax highlighting and headers/footers

### 🎨 Editing
- GtkSourceView syntax highlighting with a language picker in the status bar
- Every installed GtkSourceView color scheme, plus automatic dark mode
- Word wrap, line numbers, current-line highlight and right margin
- Auto-indent and “insert spaces instead of tabs”
- Configurable tab width and font family/size
- Search & replace with match-case and regular expressions
- Zoom in/out/reset

### 🧩 Plugins
A compile-time Rust plugin registry. Built-in plugins:
- **Word Count** â€” words, lines and characters
- **Transform** â€” uppercase/lowercase the selection

## 🖥️ Tech stack

| Layer | Choice |
|---|---|
| Language | Rust (edition 2024) |
| UI framework | [Relm4](https://relm4.org/) 0.11 |
| Toolkit | GTK4 |
| Editor widget | GtkSourceView 5 |
| Persistence | JSON state file via Serde |

## 🚀 Build & run

Prerequisites: a Rust toolchain and GTK4/GtkSourceView 5 development files.

On Arch Linux:

```bash
sudo pacman -S --needed base-devel gtk4 gtksourceview5
```

Then:

```bash
git clone https://github.com/cybercoretech/rustpad.git
cd rustpad
cargo run
```

Run the tests:

```bash
cargo test
```

## ⌨️ Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+N` | New tab |
| `Ctrl+O` | Open file |
| `Ctrl+S` | Save |
| `Ctrl+Shift+S` | Save as |
| `Ctrl+W` | Close tab |
| `Ctrl+Q` | Quit |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / redo |
| `Ctrl+X` / `Ctrl+C` / `Ctrl+V` | Cut / copy / paste |
| `Ctrl+A` | Select all |
| `Ctrl+F` / `Ctrl+H` | Find / replace |
| `Ctrl+P` | Print |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| `Ctrl+,` | Preferences |
| `F11` | Fullscreen |
| `Esc` | Close search bar |

## 🗂️ Project layout

```
rustpad/
├── src/
│   └── main.rs          # Relm4 app, document model, plugins, persistence
├── docs/
│   └── screenshots/     # README images
├── Cargo.toml
└── README.md
```

Per-user state (recent files, session, preferences) lives in:

```
~/.config/rustpad/state.json
```

## 🔌 Writing a plugin

Plugins implement a small trait and are registered at startup:

```rust
struct MyPlugin;

impl Plugin for MyPlugin {
    fn name(&self) -> &'static str { "My Plugin" }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![PluginCommand {
            id: "my-command",
            label: "Do Something",
            run: my_command,
        }]
    }
}

fn my_command(context: &PluginContext) {
    // context.buffer, context.window, context.path
}
```

Register it in `AppModel::init`:

```rust
plugins: vec![
    Box::new(WordCountPlugin),
    Box::new(TransformPlugin),
    Box::new(MyPlugin),
],
```

Because Rust has no stable plugin ABI, plugins are compiled into the binary rather than loaded as `.so` files.

## ⚠️ Limitations

- Encoding detection is best-effort; unusual legacy encodings may be read as Windows-1252.
- Autosave only applies to documents that already have a file path.
- No split view, LSP integration or dynamic plugin loading (yet).
- The GUI layer is not exercised by automated tests; core file/encoding/state logic is.

## 🙏 Credits

- Inspired by **Mousepad** (Xfce) and **Xed** (Linux Mint).
- Built on the excellent [GTK4](https://www.gtk.org/), [GtkSourceView](https://gitlab.gnome.org/GNOME/gtksourceview) and [Relm4](https://relm4.org/) projects.
