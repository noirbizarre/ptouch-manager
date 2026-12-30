# AGENTS.md

Notes for anyone — human or otherwise — changing this repository.

## What this project is

A GTK4 and libadwaita desktop application for Brother P-Touch label printers.
Linux only, distributed through the AUR. The printer protocol comes from
`ptouch-core` ([vowstar/ptouch-rs](https://github.com/vowstar/ptouch-rs)), which
is why the project is licensed GPL-3.0-or-later.

## Non-negotiable invariants

Each of these should be enforced by a hook or a test. An invariant nothing
checks is a comment, and it will be violated.

1. **`printer/`, `document/` and `editor/` use no GTK** — enforced by `tests/architecture.rs`.
2. **`ui/` never touches USB: it goes through `printer::Backend`** — enforced by
   `tests/architecture.rs`.
3. **Tests use no real printer** — widget tests pass `FakePrinters` as the backend.
4. **The udev rule covers every usable model** — enforced by a test in
   `src/printer/usb.rs`.

## Layout

```text
src/
├── main.rs     the ptouch-manager binary, and the logic it runs
├── cli.rs      argument types only
├── i18n.rs     translation with Fluent
├── document/   the label, without GTK
│   ├── mod.rs        the label and the order of its objects
│   ├── units.rs      physical lengths and rotations
│   ├── object.rs     texts, images, lines, shapes, frames, codes, tables and their geometry
│   ├── code.rs       what each type of code accepts, its modules and dots
│   ├── table.rs      rows, columns and merged cells
│   ├── load.rs       reading an image file
│   ├── file.rs       reading and writing label files
│   ├── media.rs      the tape and its print area
│   ├── validate.rs   what is wrong with a label and what to do
│   ├── format.rs     the serialized form and its version
│   └── render.rs     translation to `ptouch-render`
├── editor/     the state of the editor, without GTK
│   ├── mod.rs        selection, pointer and history
│   ├── commands.rs   the commands on objects
│   ├── label.rs      the settings of the label
│   ├── view.rs       zoom and screen-to-label conversion
│   └── drag.rs       what is under the pointer, moving and resizing
├── printer/    printers, without GTK
│   ├── mod.rs        the types and the `Backend` trait
│   ├── state.rs      which printer is selected and what each one is doing
│   ├── settings.rs   how a job can be finished
│   ├── problem.rs    what can go wrong and what the user can do
│   └── usb.rs        USB enumeration, hotplug, status and printing through `ptouch-core`
├── ui/         the GTK4 and libadwaita interface
│   ├── mod.rs        application activation and keyboard shortcuts
│   ├── test_support.rs   what the widget tests share
│   ├── window.rs     header bar, empty state, actions and breakpoints
│   ├── palette.rs    the objects that can be added to a label
│   ├── canvas.rs     draws the label, takes the pointer and the keyboard
│   ├── in_place.rs   typing a text directly on the label
│   ├── files.rs      saving, opening and the question before changes are lost
│   ├── print/        the preview shown before printing, and the job settings
│   ├── printers.rs   runs the blocking printer calls off the main loop
│   ├── store.rs      holds a piece of state and notifies the views
│   └── inspector/    one file per group of settings
└── error.rs    the binary's error type
tests/
├── architecture.rs   the module boundaries
└── translations.rs   the texts that must come from a catalog
i18n/           one catalog per language, see CONTRIBUTING.md
```

There is no library crate: nothing here is a public API. Move logic into
modules of the binary, not into a `lib.rs`.

Commands are `GAction`s declared in `ui/window.rs`. A feature enables its action
and connects it, and its button, menu item and shortcut follow. The window
adapts at 720sp, where the inspector becomes an overlay. The palette
stays centred under the label, and must fit the narrowest window, 360px. The
tests in `ui/window.rs` cover these widths: extend them when you change the
layout or an action. Widget tests use
`#[gtk::test]`, and `mise test:headless` runs them without opening windows.

Every text a user reads comes from a catalog through `fl!`, in every language: see [CONTRIBUTING.md](CONTRIBUTING.md#translations).

## Style

**Every non-obvious line carries a comment saying why.** Not what — the code
says what. Ideally naming the failure it prevents. A comment that restates the
code is worse than none.

**Errors are typed and actionable.** `thiserror` for the error type, `miette` to render it at the
binary edge. A diagnostic must carry the two things the user does not
already know: what specifically failed, and what to do about it. Diagnostic
codes are `ptouch_manager::<module>::<kind>`, and a code is a public identifier
users grep for — renaming one is a breaking change.

**Test names are sentences.** `an_unchanged_input_produces_no_output`, not
`test_run_2`. The name should say what would be broken if it failed.

## Commits

Conventional Commits, enforced by Commitizen with Emotional on `commit-msg`. The type becomes a
changelog heading, so choose it as if someone will read it in release notes —
because they will.

## Releases

Driven by gh-ship. Never bump a version or push a tag by hand: `cliff.toml`
derives the version from the commit history, `prepare-release` applies it, and
`.github/ship.yml` is the contract between them. See CONTRIBUTING.md.

## Before you push

Follow [CONTRIBUTING.md's validation guidance](CONTRIBUTING.md#before-you-push)
to choose checks relevant to the change and report any skipped checks in your
handoff or PR description.

## This repository is generated from a template

The toolchain, hooks, CI and release workflows come from
[rust.tpl](https://github.com/noirbizarre/rust.tpl) and are updated with
`git tpl update`. Files carrying template-owned content end with
project-specific section markers: add below them. Global mise tools instead go
between the begin/end project-specific tools markers inside `[tools]`.

Changing template-owned content here fixes it in one repository. Changing it in
the template fixes it in all of them — prefer that.
