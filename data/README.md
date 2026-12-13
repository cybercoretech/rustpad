# Bundled editor data

rustpad prepends these directories to GtkSourceView's search paths at startup
(see `register_data_paths` in `src/main.rs`):

- `styles/` → `GtkSourceStyleSchemeManager`
- `languages/` → `GtkSourceLanguageManager`

## styles/

- **30 schemes from [mig/gedit-themes](https://github.com/mig/gedit-themes).**
  Upstream ships no license file. The only changes made here are mechanical
  GtkSourceView 5 compatibility fixes: a valid XML declaration and a
  `version="1.0"` attribute on the `<style-scheme>` element.
- **10 schemes authored for rustpad**, palette-adapted for GtkSourceView 5:
  Catppuccin Mocha, Dracula, Nord, Graphite, Colloid, Ayu Dark, Omni,
  DarkKnight, Blue Mood and ZeroCode Dark.

## languages/

**172 language definitions from
[ThiefMD/custom-gtksourceview-languages](https://github.com/ThiefMD/custom-gtksourceview-languages).**
Each file carries the GtkSourceView LGPL-2.1-or-later header.

## Runtime lookup order

1. `$XDG_DATA_HOME/rustpad` (default `~/.local/share/rustpad`)
2. `/usr/share/rustpad`
3. the repository's `data/` directory (development builds)
