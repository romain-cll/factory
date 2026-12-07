# Bundled fonts

- `Inter[opsz,wght].ttf` — Inter variable font (weights 100–900), by Rasmus Andersson. License: SIL Open Font License 1.1 (`OFL-Inter.txt`).
- `JetBrainsMono[wght].ttf` — JetBrains Mono variable font (weights 100–800), by Philipp Nurullin / JetBrains. License: SIL Open Font License 1.1 (`OFL-JetBrainsMono.txt`).

Both fonts are embedded at compile time via `include_bytes!` so the UI does not
depend on fonts installed on the user's machine. If loading ever fails, the app
logs the error and falls back to the system UI font.
