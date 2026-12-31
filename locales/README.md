# Interface text

Every word Tetplayer shows on screen comes from a file in this folder.
Nothing is hard-coded in the program, so you can reword anything without
touching Rust.

- `en.toml` is English and the reference for all other languages.
- The language is chosen in Settings. Each `.toml` file here shows up there
  under the name in its `[meta]` section.
- Changes are picked up the next time you start the app, or when you switch
  language in Settings.

## Editing text

Open `en.toml` in any text editor. Each line looks like

```toml
nothing_playing = "Nothing playing"
```

Change the part in quotes. Leave the part before `=` alone; that is how the
program finds the text.

Words in braces, such as `{count}`, `{name}` or `{title}`, are replaced by
the program. Keep them, but you can move them within the sentence.

Some entries come in two forms:

```toml
songs = { one = "1 song", other = "{count} songs" }
```

`one` is used when the number is exactly 1, `other` for every other number.

Text under `[phone.…]` replaces the text of the same name in the Android
version, where the wording has to differ: `[phone.playlist] empty` is shown
instead of `[playlist] empty`. Anything not listed there is the same on both.

## Adding a language

1. Copy `en.toml` to a new file named after the language code, for example
   `zh-CN.toml`, `ja.toml` or `de.toml`.
2. Change `name` in the `[meta]` section to the language's own name (for
   example `简体中文`).
3. Translate the text. Anything you leave out, or delete, is shown in
   English, so you can translate a bit at a time.
4. Choose the language in Settings.

## Style used in the English text

- Plain words. Say what a button does ("Import files", "Remove from library").
- Short sentences. Hints explain one thing.
- No exclamation marks, no marketing words, no jokes in error messages.
- Error messages say what happened and, where possible, what to do next.

If you find a string that is missing from `en.toml` (the program shows the
raw key, like `menu.something`, in its place), please open an issue.
