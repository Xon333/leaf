---
name: leaf-config
description: Inspect or change Leaf settings and key bindings, identify conflicting keys, or repair a “Could not load settings” error in config.toml.
---

# leaf-config: settings and keys

A view reads its key bindings when it starts. Reopen the view after changing them.

## Find out first

```bash
leaf config path    # where the file is: $XDG_CONFIG_HOME/leaf/config.toml, else ~/.config/leaf/config.toml
leaf config keys    # every key table, every action, its default keys and what it does
leaf config translate # an example [translate] table to copy
leaf config check   # reads the file as leaf would; exits 1 and names the problem when it can't
```

Run `leaf config keys` before you name an action. The names come from leaf itself, so don't guess them from memory. If the file exists, read it before you edit and keep what the person already set.

## Extensions

Use `leaf extension list --installed --json` on the session host and `leaf extension info <id> --offline` for a community command's defaults and choices. Put overrides under `[extensions.<id>]` in this same file. For example:

```toml
[extensions.clock]
timezone = "Asia/Kolkata"
format = "24h"
show_seconds = true
```

Keep existing sections. `[extensions.reader]`, `[extensions.board]`, `[extensions.diff]`, `[extensions.plan]`, `[extensions.git]`, `[extensions.translate]` and `[extensions.sim]` can also hold the corresponding built-in settings (`sim` maps to `[simulator]`). Don't define a value twice. Leave `[keys.*]` and `[[agents]]` in their original places.

Run `leaf config check`. It checks installed extensions without running code and warns about absent ones. Keep their tables. Don't install or enable a program to clear a warning, or copy the local installation record between machines.

## Change only the requested setting

Use the [configuration reference](https://leaf.dipxsy.app/docs/configuration) for reader, diff, outline and plan settings. `leaf config translate` prints the translation table for the installed version. Translation sends the page text to the configured command or API; use an environment variable rather than printing a key.

`leaf config keys` emits the supported tables, action names, default bindings and descriptions for this binary; it's not a readback of local overrides. Read the actual config before reporting a conflict. For example, under `[keys.reader]`, `quit = ["q", "ctrl+q"]` replaces that action's bindings and `pen = []` unbinds it. Leave unrelated actions and tables alone.

Text you type keeps its own keys and can't be rebound. That covers comment and note boxes, find, go to page, the ask box, the voice picker, the outline's filter, the list filters in `leaf pr` and the file picker, board text, and the merge, close and re-run menus. Letters type there.

## Writing keys

- A character as itself: `"q"`, `"G"`, `"?"`, `"+"`, `"<"`. Case matters, so `"G"` is shift+g. `"shift+g"` means the same thing.
- Named keys: `space`, `enter`, `esc`, `tab`, `backtab` (or `shift+tab`), `backspace`, `delete`, `insert`, `up`, `down`, `left`, `right`, `home`, `end`, `pageup`, `pagedown`, `f1` to `f12`.
- Modifiers go before the key with `+`: `ctrl+d`, `alt+enter`, `ctrl+shift+z` (same as `ctrl+Z`). Use `ctrl`, `alt` (or `option`) and `shift`. `cmd` isn't one: the terminal doesn't pass it to leaf.
- `ctrl++` is ctrl with plus.

## How bindings combine

- Setting an action replaces that action's keys. The rest of the table stays at its defaults.
- When you give an action a key it didn't have, any other action that had that key by default loses it. That way each key does one thing. Keys an action already had stay where they were, so restating `next_match = "n"` leaves `n` on `next_page` too.
- A reader color (`color_1` to `color_6`) can't share a key with a `keys.ink` action: with a stroke picked, ink keys are heard first.
- Naming the same new key for two actions in one table is an error. Some keys are shared by default and that's fine: in the reader `n` finds the next match while a search has one on the page and turns the page otherwise. Restating defaults never changes anything.
- A key with modifiers wins over the plain key, so `ctrl+d` and `d` can do different things. A plain key also answers with ctrl or alt held when nothing else claims that combination.
- Tables are separate. Rebinding `quit` in `keys.reader` doesn't touch `keys.diff`.
- `?` in each view lists the keys as configured, and hints at the bottom follow them too.

## Doing it

1. Run `leaf config path` and read the file if it exists.
2. Run `leaf config keys` and find the table and action. If the person names a key rather than an action, search the output for that key in the right table.
3. Check what the new key does now in that table. If another action has it, say which action loses it before you edit.
4. Edit only the lines you need, under the right `[keys.<table>]` header. Create the file and its folder if they don't exist.
5. Run `leaf config check`. If it fails, fix the line it names and run it again.
6. Tell the person what changed, which key the other action lost if any, and that it applies the next time they open leaf.

## When leaf won't start

`Could not load settings in <path>` means the file didn't read, and leaf opens nothing until it does. If the file breaks while `leaf pr` is already open, its Code tab shows the error and stays closed. The message names the table, action and key, for example ``keys.reader.quit: `ctl+q` is not a key: `ctl` is not a modifier; use ctrl, alt or shift``. A misspelled action lists the actions the table has. Fix that line, or delete it to go back to the default, then run `leaf config check`.
