# board

The drawing boards of the app. It started as a copy of
[gpui-excalidraw](https://github.com/LittleGuest/gpui-excalidraw) 0.1.9, commit
`2641e1b9c00b51e5e8329094a7d88cd1223ed630`, under the MIT license in `LICENSE-MIT`.
The fonts are under the license in `assets/fonts/LICENSE-OFL.md`.

## Changes

- GPUI and its kit in the versions of the app; themes, focus and files come from the app.
- Files have the points of lines relative to their first one, as in Excalidraw. The
  original kept them absolute, so its drawings and those of Excalidraw did not match.
- `core/file.rs` reads older files and merges two versions of a drawing.
- The dark theme turns the colors of the drawing around, as Excalidraw does, and the arrowhead
  `arrow` is open.
- Removed: the file menu, the dialogs to save and export, the library, the welcome
  screen, the panels for language and preferences, the greyed tools and commands, and
  all languages but English and Spanish.
- The tests of the window use `tests/ui` instead of `gpui-kit`, whose test support does not
  build with `gpui-component` 1.0.0, and so broke the tests of the whole workspace.

Tests that went with the removed parts:

| Part | Tests |
| --- | --- |
| Languages | `every_locale_actually_translates_most_of_its_table`, `locale_tags_map_like_the_site_language_picker`, `the_picker_offers_upstreams_locale_list`, `undetermined_locales_fall_back_to_english`, `test_language_code_roundtrip`, `language_select_is_a_listbox_not_a_cycle`, and four of `ui_source_hygiene`, which `the_texts_are_sorted_balanced_and_complete` replaces |
| Reading and saving files | `test_insert_image_paths_reads_files`, `loading_an_unreadable_file_reports_it`, `open_requests_a_file_picker`, `save_requests_the_export_dialog`, `save_raises_the_export_dialog`, `external_file_drag…`, `test_excalidraw_file_roundtrip` (now in `core_file.rs`) |
| Export dialogs | seven `export_dialog_…`, `export_dialog_moves_the_caret_and_selects_all`, `export_image_dialog_defaults_and_dismissal`, `export_image_dialog_owns_the_keyboard`, `export_image_shortcut_requests_the_dialog`, `export_image_raises_the_dialog` |
| Library | `test_library_add_and_insert`, `test_library_remove` |
| Menu and greyed commands | `hamburger_menu_is_capped_and_scrolls`, `hamburger_menu_rows_are_clickable`, `palette_greys_out_unimplemented_upstream_commands` |
| Icons as an asset source | `asset_source_resolves…`; `ui::icons::load` has its own |
