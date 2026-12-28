//! Finds an action that is available where the focus was, by a few letters of
//! its name, and runs it there.

use gpui::{
    Action, AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
    px,
};
use gpui_base::actions::Cancel;
use gpui_component::{
    ActiveTheme as _,
    command::{Command, CommandItem, CommandState},
    h_flex,
    kbd::Kbd,
    v_flex,
};
use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{CaseMatching, Normalization, Pattern},
};

pub enum CommandPaletteEvent {
    Run(Box<dyn Action>),
    Close,
}

struct Entry {
    label: SharedString,
    action: Box<dyn Action>,
}

pub struct CommandPalette {
    state: Entity<CommandState>,
    focus: FocusHandle,
    /// Where the focus was: the actions run there, with its shortcuts.
    target: FocusHandle,
    /// By name.
    entries: Vec<Entry>,
    /// The rows, as indices into `entries`.
    matches: Vec<usize>,
    /// Action names, the most recent first.
    recent: Vec<&'static str>,
    _subscription: Subscription,
}

impl EventEmitter<CommandPaletteEvent> for CommandPalette {}

impl CommandPalette {
    pub fn new(
        actions: Vec<Box<dyn Action>>,
        recent: Vec<&'static str>,
        target: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let entries = entries(actions);
        let state = cx.new(|cx| CommandState::new(window, cx));
        state.update(cx, |state, cx| state.focus(window, cx));
        let focus = cx.focus_handle();
        // Also when the user clicks outside it.
        let subscription = cx.on_focus_out(&focus, window, |_, _, _, cx| {
            cx.emit(CommandPaletteEvent::Close);
        });
        let matches = rank(&entries, &recent, "");
        Self {
            state,
            focus,
            target,
            entries,
            matches,
            recent,
            _subscription: subscription,
        }
    }

    /// Where the focus was when it opened.
    pub fn target(&self) -> &FocusHandle {
        &self.target
    }

    fn search(&mut self, query: &str) {
        self.matches = rank(&self.entries, &self.recent, query);
    }

    fn run(&self, row: usize, cx: &mut Context<Self>) {
        if let Some(entry) = self.matches.get(row).map(|&index| &self.entries[index]) {
            cx.emit(CommandPaletteEvent::Run(entry.action.boxed_clone()));
        }
    }
}

/// The actions by their readable name.
fn entries(actions: Vec<Box<dyn Action>>) -> Vec<Entry> {
    let mut entries: Vec<_> = (actions.into_iter())
        .map(|action| Entry {
            label: humanize(action.name()).into(),
            action,
        })
        .collect();
    entries.sort_by(|a, b| a.label.cmp(&b.label));
    entries
}

/// The rows as indices into `entries`: with nothing typed, the `recent`
/// actions first and then the others in order; else the best matches first.
fn rank(entries: &[Entry], recent: &[&str], query: &str) -> Vec<usize> {
    if query.trim().is_empty() {
        let recent = |entry: &Entry| recent.iter().position(|it| *it == entry.action.name());
        let mut all: Vec<_> = (0..entries.len()).collect();
        all.sort_by_key(|&index| recent(&entries[index]).unwrap_or(usize::MAX));
        return all;
    }
    let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buffer = Vec::new();
    let mut scored: Vec<_> = (entries.iter().enumerate())
        .filter_map(|(index, entry)| {
            let label = Utf32Str::new(&entry.label, &mut buffer);
            Some((pattern.score(label, &mut matcher)?, index))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, index)| index).collect()
}

/// `workspace::ToggleLeftPanel` reads "workspace: toggle left panel".
fn humanize(name: &str) -> String {
    let mut text = String::new();
    let mut previous = ' ';
    for c in name.replace("::", ": ").replace('_', " ").chars() {
        if c.is_uppercase() && (previous.is_lowercase() || previous.is_ascii_digit()) {
            text.push(' ');
        }
        text.extend(c.to_lowercase());
        previous = c;
    }
    text
}

impl Render for CommandPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let os = cx.platform_info().os;
        let items = self.matches.iter().map(|&index| {
            let entry = &self.entries[index];
            let binding = window
                .highest_precedence_binding_for_action_in(entry.action.as_ref(), &self.target);
            let keys = binding.as_ref().map(|binding| {
                let keys = binding.keystrokes().iter();
                keys.map(|key| key.inner().unparse(os))
                    .collect::<Vec<_>>()
                    .join(" ")
            });
            let kbd = Kbd::binding_for_action_in(entry.action.as_ref(), &self.target, window);
            let label = entry.label.clone();
            CommandItem::new().label(label.clone()).child(move |_, cx| {
                let selector = format!("command-{label}");
                h_flex()
                    .debug_selector(move || selector)
                    .w_full()
                    .gap_2()
                    .justify_between()
                    .child(div().min_w_0().truncate().child(label.clone()))
                    .children(kbd.clone().map(|kbd| {
                        let selector = format!("shortcut-{}", keys.clone().unwrap_or_default());
                        div()
                            .debug_selector(move || selector)
                            .text_color(cx.theme().muted_foreground)
                            .child(kbd)
                    }))
            })
        });
        let (query_palette, run_palette) = (cx.weak_entity(), cx.weak_entity());
        let command = Command::new(&self.state)
            .items(items.collect::<Vec<_>>())
            .filterable(false)
            .placeholder("Run a command")
            .max_h(px(400.))
            .on_query(move |query, _, cx| {
                // The window is closing if this fails.
                let _ = query_palette.update(cx, |this, cx| {
                    this.search(query);
                    cx.notify();
                });
            })
            .on_confirm(move |path, _, cx| {
                // The window is closing if this fails.
                let _ = run_palette.update(cx, |this, cx| this.run(path.row, cx));
            });
        v_flex()
            .debug_selector(|| "command-palette".into())
            .track_focus(&self.focus)
            .w(px(560.))
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .bg(cx.theme().popover)
            .shadow_lg()
            // Escape closes it at once, also with something typed.
            .capture_action(cx.listener(|_, _: &Cancel, _, cx| {
                cx.emit(CommandPaletteEvent::Close);
                cx.stop_propagation();
            }))
            .child(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    gpui::actions!(
        palette_test,
        [OpenQuickly, Save, ToggleLeftPanel, ToggleRightPanel]
    );

    fn labels(query: &str, recent: &[&str]) -> Vec<SharedString> {
        let entries = entries(vec![
            Box::new(Save),
            Box::new(ToggleRightPanel),
            Box::new(OpenQuickly),
            Box::new(ToggleLeftPanel),
        ]);
        let rows = rank(&entries, recent, query);
        rows.into_iter()
            .map(|row| entries[row].label.clone())
            .collect()
    }

    #[test]
    fn ranks_by_letters_and_puts_the_recent_first() {
        assert_eq!(
            labels("left panel", &[]),
            ["palette test: toggle left panel"]
        );
        assert_eq!(labels("tgl", &[]).len(), 2, "scattered letters");
        assert_eq!(
            labels(
                "",
                &["palette_test::Save", "palette_test::ToggleRightPanel"]
            ),
            [
                "palette test: save",
                "palette test: toggle right panel",
                "palette test: open quickly",
                "palette test: toggle left panel",
            ]
        );
    }

    #[test]
    fn names_read_as_words() {
        assert_eq!(
            humanize("workspace::ToggleLeftPanel"),
            "workspace: toggle left panel"
        );
        assert_eq!(humanize("input::MoveUp"), "input: move up");
        assert_eq!(
            humanize("git_panel::Stage2Files"),
            "git panel: stage2 files"
        );
    }
}
