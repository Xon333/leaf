# Leaf development

Leaf is a Rust workspace; Cargo builds the reader and extensions. The website is separate. Start with [development](docs/development.md) for builds, CI, benchmarks and release steps. Do not publish a release or deploy the site without approval.

- The feature registry is `extensions/builtin/mod.rs`; `src/app.rs` dispatches. For a command change, update its usage, four shell completions, matching manual and skill, and the reserved catalog names. Validate community extensions without executing their programs. See the [extension guide](extensions/README.md).
- Keys belong in the view’s `actions!` table. New settings need a serde default, validation in `src/config.rs` and an entry in [configuration](docs/configuration.md).
- `src/skills.rs` embeds the seven shipped skills; register a new skill there and in the agent hook. `lua/leaf/init.lua` implements Rex palette actions. Ask Leaf for settings with `rex.exec` instead of duplicating Rust logic.
- macOS helpers use the source lists in `crates/leaf-assets/build.rs`. Add new Swift files to the corresponding list. Do not block AppKit on Rex, simctl or locks. Handle missing private Apple frameworks at run time, and gate Darwin-only code so Linux still builds.
- Run `cargo fmt --all -- --check` and the [workspace checks](docs/development.md). For Models, also check `cargo check --locked --no-default-features --features packages,models --bin leaf-models`. For native panes, run the [layout tests](.github/workflows/browser-layout.yml); building locally can downgrade helper failures to warnings. For `lua/leaf/init.lua`, run `luac -p lua/leaf/init.lua`.
- On a simulator you boot yourself, wait after `simctl bootstatus` for accessibility to settle before the first snapshot; restore your settings and shut it down afterwards.
- User-visible changes belong under Unreleased in `CHANGELOG.md` (shown in Leaf). Keep messages actionable: say what happened and how to recover. Do not edit embedded third-party sources by hand.
