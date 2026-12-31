# Contributing

Thanks for helping. A few ground rules keep the app small and easy to change.

## Before you start

- Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). It lists where to make
  the usual kinds of change.
- For anything large, open an issue first so we can agree on the approach.

## Rules

- **No web views.** No Electron, Tauri, CEF or embedded browsers.
- **Mind memory and CPU.** Nothing should run every frame unless it has to.
  Long work goes on a background thread. Don't keep full-size images or
  whole files in memory.
- **All visible text goes in `locales/en.toml`.** Use `t("section.key")`,
  `tf(...)` for placeholders and `tn(...)` for counts. Write plain English
  (see `locales/README.md` for the style).
- **Never change the user's files without being asked.** Reading is fine.
  Writing tags only happens when the user ticks the box in the edit dialog.
- **Online lookups stay optional** and send no more than needed.
- **Plugins API:** if you change `src/plugins.rs`, update
  `docs/PLUGINS.md`, and raise `API_VERSION` for breaking changes.

## Before sending a pull request

```sh
cargo fmt
cargo clippy --release
cargo test
```

and try the change in the app on at least one of Windows or Linux. If it
changes what people see, check the phone layout too: `cargo run --release --
--phone`. Building for Android is explained in
[docs/ANDROID.md](docs/ANDROID.md).

## Design notes

The interface avoids decoration that does not help: no gradients, glows,
glass effects, pulsing indicators or emoji icons. Icons are drawn as vector
shapes in `src/ui/icons.rs`. Text sizes come from the theme and are never
smaller than 12 points. Keep contrast readable in both themes.
