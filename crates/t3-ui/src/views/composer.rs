//! The prompt box shared by every screen: a clearly bordered text area with the
//! model, reasoning and permission controls underneath, and the `@` / `/` helper.
use crate::theme::zpx;

use crate::app::EggspireApp;
use crate::assets::icon;
use crate::state::Menu;
use crate::theme::{BUTTON_RADIUS, EggspireTheme};
use crate::views::kit::{btn_outline, kbd, line};
use gpui_kit::component::input::Textarea;
use gpui_kit::{
    Animation, AnimationExt, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, deferred, div, svg,
};
use t3_proto::{RUNTIME_MODES, runtime_mode_label};

/// Short fade-and-rise used by every popup, so they all open the same way.
fn fade_up(el: gpui_kit::Stateful<Div>, id: &'static str) -> impl IntoElement {
    el.with_animation(
        id,
        Animation::new(std::time::Duration::from_millis(140)).with_easing(gpui_kit::ease_out_quint()),
        |this, d| this.opacity(d).mt(zpx(6.0 * (1.0 - d))),
    )
}

fn panel(theme: &EggspireTheme, id: &'static str) -> gpui_kit::Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .bottom(zpx(38.0))
        .left(zpx(0.0))
        .min_w(zpx(300.0))
        .max_h(zpx(300.0))
        .overflow_y_scroll()
        .p(zpx(6.0))
        .flex()
        .flex_col()
        .gap(zpx(2.0))
        .rounded(zpx(12.0))
        .bg(theme.input_bg)
        .border_1()
        .border_color(theme.input_border)
        .shadow_lg()
        .occlude()
}

fn row(
    theme: &EggspireTheme,
    id: SharedString,
    label: impl Into<SharedString>,
    selected: bool,
    cx: &mut Context<EggspireApp>,
    on: impl Fn(&mut EggspireApp, &mut Context<EggspireApp>) + 'static,
) -> impl IntoElement {
    let hover = theme.active_bg;
    let mut r = div()
        .id(id)
        .flex()
        .items_center()
        .h(zpx(34.0))
        .px(zpx(10.0))
        .rounded(zpx(8.0))
        .text_size(zpx(14.0))
        .text_color(theme.text)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .on_click(cx.listener(move |this, _, _, cx| {
            on(this, cx);
            cx.notify();
        }))
        .child(line(label).truncate());
    if selected {
        r = r.bg(theme.active_bg).font_weight(FontWeight::MEDIUM);
    }
    r.test_support()
}

fn group_label(theme: &EggspireTheme, text: String) -> Div {
    div().px(zpx(10.0)).pt(zpx(8.0)).pb(zpx(4.0)).child(
        line(text).text_size(zpx(12.0)).text_color(theme.text_muted).font_weight(FontWeight::MEDIUM),
    )
}

/// A small control under the text: label plus chevron, opening a menu above it.
fn control(
    theme: &EggspireTheme,
    app: &EggspireApp,
    menu: Menu,
    id: &'static str,
    label: String,
    panel_el: Option<gpui_kit::Stateful<Div>>,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let open = app.state.menu == Some(menu);
    let hover = theme.active_bg;
    let mut btn = div()
        .id(id)
        .flex()
        .items_center()
        .gap(zpx(4.0))
        .h(zpx(30.0))
        .px(zpx(10.0))
        .rounded(zpx(BUTTON_RADIUS))
        .text_size(zpx(13.0))
        .text_color(theme.text_secondary)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.toggle_menu(menu);
            cx.notify();
        }))
        .child(line(label).truncate())
        .child(svg().path(icon("chevron")).size(zpx(14.0)).text_color(theme.text_tertiary));
    if open {
        btn = btn.bg(theme.active_bg);
    }
    div()
        .relative()
        .flex_shrink_0()
        .child(btn.test_support())
        .children(panel_el.filter(|_| open).map(|p| deferred(fade_up(p, "anim-menu")).with_priority(2)))
}

fn model_panel(app: &EggspireApp, theme: &EggspireTheme, cx: &mut Context<EggspireApp>) -> gpui_kit::Stateful<Div> {
    let mut p = panel(theme, "menu-model")
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            this.state.dismiss_menu();
            cx.notify();
        }));
    let choices = app.state.model_choices();
    let mut providers: Vec<String> = Vec::new();
    for c in &choices {
        if !providers.contains(&c.provider) {
            providers.push(c.provider.clone());
        }
    }
    let browsing = app
        .state
        .menu_provider
        .clone()
        .filter(|b| providers.contains(b))
        .unwrap_or_else(|| app.state.selected_model_provider.clone());
    let mut tabs = div().flex().flex_row().flex_wrap().gap(zpx(4.0)).p(zpx(4.0)).pb(zpx(6.0));
    for prov in providers {
        let active = prov == browsing;
        let name = app.state.agent_name(&prov);
        let hover = theme.active_bg;
        let target = prov.clone();
        let mut chip = div()
            .id(SharedString::from(format!("model-tab-{prov}")))
            .flex()
            .items_center()
            .h(zpx(28.0))
            .px(zpx(10.0))
            .rounded(zpx(8.0))
            .border_1()
            .border_color(theme.border_strong)
            .text_size(zpx(13.0))
            .text_color(theme.text)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.menu_provider = Some(target.clone());
                cx.notify();
            }))
            .child(line(name));
        if active {
            chip = chip.bg(theme.active_bg).font_weight(FontWeight::MEDIUM);
        }
        tabs = tabs.child(chip.test_support());
    }
    p = p.child(tabs);
    for c in choices.into_iter().filter(|c| c.provider == browsing) {
        let selected = app.state.selected_model_provider == c.provider
            && app.state.selected_model_name == c.model;
        let (prov, model) = (c.provider.clone(), c.model.clone());
        p = p.child(row(
            theme,
            SharedString::from(format!("model-{}-{}", c.provider, c.model)),
            c.label.clone(),
            selected,
            cx,
            move |this, _| this.state.set_model(&prov, &model),
        ));
    }
    p
}

fn effort_panel(app: &EggspireApp, theme: &EggspireTheme, cx: &mut Context<EggspireApp>) -> Option<gpui_kit::Stateful<Div>> {
    let opt = app.state.effort_option()?;
    let current = app.state.effort_label();
    let mut p = panel(theme, "menu-effort").on_mouse_down_out(cx.listener(|this, _, _, cx| {
        this.state.dismiss_menu();
        cx.notify();
    }));
    p = p.child(group_label(theme, "Tingkat reasoning".to_string()));
    for c in opt.choices {
        let id = c.id.clone();
        let selected = current.as_deref() == Some(c.label.as_str());
        p = p.child(row(
            theme,
            SharedString::from(format!("effort-{}", c.id)),
            c.label,
            selected,
            cx,
            move |this, _| this.state.set_effort(&id),
        ));
    }
    Some(p)
}

fn perm_panel(app: &EggspireApp, theme: &EggspireTheme, cx: &mut Context<EggspireApp>) -> gpui_kit::Stateful<Div> {
    let mut p = panel(theme, "menu-perm").on_mouse_down_out(cx.listener(|this, _, _, cx| {
        this.state.dismiss_menu();
        cx.notify();
    }));
    for m in RUNTIME_MODES {
        p = p.child(row(
            theme,
            SharedString::from(format!("perm-{m}")),
            runtime_mode_label(m),
            app.state.permission_mode == m,
            cx,
            move |this, _| this.state.set_permission_mode(m),
        ));
    }
    p
}

/// `@` file / `/` command list that opens above the box while a token is typed.
fn helper(app: &EggspireApp, theme: &EggspireTheme, cx: &mut Context<EggspireApp>) -> Option<gpui_kit::Stateful<Div>> {
    let c = app.state.completion()?;
    let items = app.state.completion_items();
    if items.is_empty() {
        return None;
    }
    let sel = app.state.completion_sel.min(items.len() - 1);
    let mut p = div()
        .id("composer-helper")
        .absolute()
        .bottom_full()
        .mb(zpx(6.0))
        .left(zpx(0.0))
        .w(zpx(460.0))
        .p(zpx(6.0))
        .flex()
        .flex_col()
        .rounded(zpx(12.0))
        .bg(theme.input_bg)
        .border_1()
        .border_color(theme.input_border)
        .shadow_lg()
        .occlude();
    for (i, (name, hint)) in items.into_iter().enumerate() {
        let shown = format!("{}{}", c.trigger, name);
        let hover = theme.active_bg;
        let mut r = div()
            .id(SharedString::from(format!("helper-{i}")))
            .flex()
            .items_center()
            .gap(zpx(12.0))
            .h(zpx(34.0))
            .px(zpx(10.0))
            .rounded(zpx(8.0))
            .text_size(zpx(14.0))
            .text_color(theme.text)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _, window, cx| this.pick_completion(i, window, cx)))
            .child(line(shown).flex_shrink_0());
        if !hint.is_empty() {
            r = r.child(line(hint).truncate().text_size(zpx(12.0)).text_color(theme.text_muted));
        }
        if i == sel {
            r = r.bg(theme.active_bg);
        }
        p = p.child(r.test_support());
    }
    Some(p)
}

/// The prompt box. `hero` makes it taller for the work-list landing page.
pub fn composer(
    app: &EggspireApp,
    is_split: bool,
    thread_id: &str,
    is_running: bool,
    hero: bool,
    theme: &EggspireTheme,
    cx: &mut Context<EggspireApp>,
) -> Div {
    let prefix = if is_split { "split" } else { "main" };
    let input = if is_split { &app.split_input } else { &app.main_input };

    let mut controls = div()
        .flex()
        .items_center()
        .gap(zpx(2.0))
        .px(zpx(10.0))
        .pb(zpx(10.0))
        .h(zpx(44.0));

    if !is_split {
        controls = controls
            .child(
                div()
                    .id("btn-attach")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(zpx(30.0))
                    .rounded(zpx(BUTTON_RADIUS))
                    .cursor_pointer()
                    .hover({
                        let h = theme.active_bg;
                        move |s| s.bg(h)
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.start_file_mention(window, cx)))
                    .child(svg().path(icon("plus")).size(zpx(16.0)).text_color(theme.text_secondary))
                    .test_support(),
            )
            .child(control(
                theme,
                app,
                Menu::Model,
                "btn-model",
                app.state.selected_model_label(),
                Some(model_panel(app, theme, cx)),
                cx,
            ));
        if let Some(label) = app.state.effort_label() {
            controls = controls.child(control(
                theme,
                app,
                Menu::Effort,
                "btn-effort",
                label,
                effort_panel(app, theme, cx),
                cx,
            ));
        }
        controls = controls.child(control(
            theme,
            app,
            Menu::Perm,
            "btn-perm",
            app.state.permission_label().to_string(),
            Some(perm_panel(app, theme, cx)),
            cx,
        ));
    }
    controls = controls.child(div().flex_1());

    let waiting = app
        .state
        .store
        .thread_detail(thread_id)
        .is_some_and(|d| d.pending_approval.is_some());
    if is_running && !waiting && !is_split {
        let tid = thread_id.to_string();
        controls = controls.child(
            btn_outline(theme, SharedString::from(format!("btn-stop-{prefix}")), "Hentikan", None)
                .h(zpx(32.0))
                .mr(zpx(8.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.stop_thread(&tid);
                    cx.notify();
                }))
                .test_support(),
        );
    }
    controls = controls.child(
        div()
            .id(SharedString::from(format!("btn-send-{prefix}")))
            .flex()
            .items_center()
            .gap(zpx(6.0))
            .h(zpx(32.0))
            .px(zpx(14.0))
            .rounded(zpx(BUTTON_RADIUS))
            .bg(theme.btn_primary_bg)
            .text_color(theme.btn_primary_fg)
            .text_size(zpx(13.0))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| this.send(is_split, window, cx)))
            .child(line("Kirim"))
            .child(kbd("Ctrl \u{21b5}"))
            .test_support(),
    );

    let mut boxed = div()
        .relative()
        .flex()
        .flex_col()
        .rounded(zpx(14.0))
        .bg(theme.input_bg)
        .border_1()
        .border_color(theme.input_border)
        .shadow_md()
        .child(
            div()
                .px(zpx(16.0))
                .pt(zpx(14.0))
                .text_size(zpx(15.0))
                .text_color(theme.text)
                .child(Textarea::new(input).appearance(false).h(zpx(if hero { 96.0 } else { 64.0 }))),
        )
        .child(controls);
    if !is_split {
        if let Some(h) = helper(app, theme, cx) {
            boxed = boxed.child(deferred(fade_up(h, "anim-helper")).with_priority(3));
        }
    }

    div().flex_shrink_0().px(zpx(20.0)).pt(zpx(8.0)).pb(zpx(18.0)).child(boxed)
}
