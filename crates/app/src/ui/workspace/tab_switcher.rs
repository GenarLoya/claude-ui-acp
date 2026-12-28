//! Ctrl+Tab: the open tabs, the most recently used first. Each Tab while Ctrl
//! is held moves to the next one, and letting go of Ctrl switches to it.

use domain::state;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, ModifiersChangedEvent,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};

use super::Workspace;

pub(super) struct TabSwitcher {
    /// The most recently used first.
    tabs: Vec<state::Tab>,
    selected: usize,
}

impl Workspace {
    /// Moves to the next tab, or by `back` to the previous one, opening the
    /// switcher with the tab used before the active one.
    pub(super) fn switch_tab(&mut self, back: bool, cx: &mut Context<Self>) {
        let switcher = self.tab_switcher.get_or_insert_with(|| {
            let tabs = &self.state.layout.tabs;
            let mut ordered: Vec<_> = (self.recent_tabs.iter())
                .filter(|tab| tabs.contains(tab))
                .cloned()
                .collect();
            let rest: Vec<_> = (tabs.iter())
                .filter(|tab| !ordered.contains(tab))
                .cloned()
                .collect();
            ordered.extend(rest);
            TabSwitcher {
                tabs: ordered,
                selected: 0,
            }
        });
        let count = switcher.tabs.len();
        if count < 2 {
            self.tab_switcher = None;
            return;
        }
        switcher.selected = match back {
            false => (switcher.selected + 1) % count,
            true => (switcher.selected + count - 1) % count,
        };
        cx.notify();
    }

    /// Opens the selected tab.
    fn confirm_tab_switch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(switcher) = self.tab_switcher.take()
            && let Some(tab) = switcher.tabs.into_iter().nth(switcher.selected)
            && self.state.layout.tabs.contains(&tab)
        {
            self.open_tab(tab, window, cx);
        }
        cx.notify();
    }

    /// Letting go of Ctrl switches.
    pub(super) fn tab_switcher_modifiers(
        &mut self,
        event: &ModifiersChangedEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tab_switcher.is_some() && !event.modifiers.control {
            self.confirm_tab_switch(window, cx);
        }
    }

    /// Escape closes it without switching.
    pub(super) fn tab_switcher_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.tab_switcher.is_some() && event.keystroke.key == "escape" {
            self.tab_switcher = None;
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(super) fn render_tab_switcher(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let switcher = self.tab_switcher.as_ref()?;
        let rows = switcher.tabs.iter().enumerate().map(|(index, tab)| {
            let label = self.tab_label(tab, cx);
            let selector = format!("switch-tab-{label}");
            let sign = self.render_tab_sign(tab, cx).map(|(_, sign)| sign);
            let selected = index == switcher.selected;
            h_flex()
                .id(("switch-tab", index))
                .debug_selector(move || selector)
                .gap_2()
                .px_2()
                .py_1()
                .rounded(cx.theme().radius)
                .when(selected, |row| row.bg(cx.theme().accent))
                .hover(|row| row.bg(cx.theme().accent))
                .cursor_pointer()
                .child(div().w_4().flex().justify_center().children(sign))
                .child(div().min_w_0().truncate().child(label))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(switcher) = &mut this.tab_switcher {
                        switcher.selected = index;
                    }
                    this.confirm_tab_switch(window, cx);
                }))
        });
        let list = v_flex()
            .debug_selector(|| "tab-switcher".into())
            .w(px(360.))
            .max_h(px(400.))
            .p_1()
            .gap_0p5()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .bg(cx.theme().popover)
            .shadow_lg()
            .children(rows);
        Some(list.into_any_element())
    }
}
