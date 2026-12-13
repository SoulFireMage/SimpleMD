use crate::llm::fetch_provider_models;
use crate::settings::{AppSettings, CatalogModel, Provider, SettingsModel};
use crate::text_field::{TextField, TextFieldEvent};
use crate::theme::{Theme, ThemeMode};
use gpui::{
    AnyElement, Context, Entity, FocusHandle, Focusable, FontWeight, IntoElement, Render,
    ScrollHandle, Subscription, Window, div, prelude::*, px,
};
use std::collections::{BTreeSet, HashMap};

const UI_FONT: &str = ".SystemUIFont";
const MONO_FONT: &str = "Consolas";

pub struct SettingsWindow {
    focus_handle: FocusHandle,
    store: Entity<SettingsModel>,
    draft: AppSettings,
    selected_tab: Provider,
    openrouter_family: String,
    key_fields: HashMap<Provider, Entity<TextField>>,
    openrouter_search: Entity<TextField>,
    custom_model_field: Entity<TextField>,
    _subs: Vec<Subscription>,
    model_list_scroll: ScrollHandle,
    family_scroll: ScrollHandle,
    is_refreshing: bool,
    status_message: Option<String>,
    error_message: Option<String>,
    theme_mode: ThemeMode,
}

impl Focusable for SettingsWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl SettingsWindow {
    pub fn new(
        store: Entity<SettingsModel>,
        theme_mode: ThemeMode,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let theme = Theme::for_mode(theme_mode);
        let draft = store.read(cx).settings.clone();
        let selected_tab = draft.active_provider;

        let initial_or_family = draft
            .provider(Provider::OpenRouter)
            .selected_model
            .split('/')
            .next()
            .filter(|f| !f.is_empty())
            .unwrap_or("all")
            .to_string();

        let mut key_fields = HashMap::new();
        let mut subs = Vec::new();

        for provider in Provider::ALL {
            let initial_key = draft.provider(provider).api_key;
            let field = cx.new(|cx| {
                TextField::new(
                    initial_key,
                    provider.key_placeholder(),
                    true,
                    theme,
                    cx,
                )
            });
            let sub = cx.subscribe(&field, move |this, field, _: &TextFieldEvent, cx| {
                let text = field.read(cx).text().to_string();
                let had_any = this.draft.has_any_api_key();
                if let Some(entry) = this.draft.providers.get_mut(&provider) {
                    entry.api_key = text.clone();
                }
                if !had_any && !text.trim().is_empty() {
                    this.draft.active_provider = provider;
                }
                cx.notify();
            });
            key_fields.insert(provider, field);
            subs.push(sub);
        }

        let openrouter_search = cx.new(|cx| {
            TextField::new("", "Filter model name or ID...", false, theme, cx)
        });
        subs.push(cx.subscribe(&openrouter_search, |_, _, _: &TextFieldEvent, cx| {
            cx.notify();
        }));

        let initial_model = draft.provider(selected_tab).selected_model;
        let custom_model_field = cx.new(|cx| {
            TextField::new(initial_model, "Enter custom model ID...", false, theme, cx)
        });
        subs.push(cx.subscribe(&custom_model_field, |this, field, _: &TextFieldEvent, cx| {
            let val = field.read(cx).text().trim().to_string();
            if !val.is_empty()
                && let Some(entry) = this.draft.providers.get_mut(&this.selected_tab)
            {
                entry.selected_model = val;
            }
            cx.notify();
        }));

        Self {
            focus_handle,
            store,
            draft,
            selected_tab,
            openrouter_family: initial_or_family,
            key_fields,
            openrouter_search,
            custom_model_field,
            _subs: subs,
            model_list_scroll: ScrollHandle::new(),
            family_scroll: ScrollHandle::new(),
            is_refreshing: false,
            status_message: None,
            error_message: None,
            theme_mode,
        }
    }

    fn switch_tab(&mut self, provider: Provider, cx: &mut Context<Self>) {
        self.selected_tab = provider;
        let selected_model = self.draft.provider(provider).selected_model;
        self.custom_model_field.update(cx, |f, cx| {
            f.set_text(selected_model, cx);
        });
        self.model_list_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        self.error_message = None;
        cx.notify();
    }

    fn select_model(&mut self, provider: Provider, model_id: String, cx: &mut Context<Self>) {
        if let Some(entry) = self.draft.providers.get_mut(&provider) {
            entry.selected_model = model_id.clone();
        }
        self.custom_model_field.update(cx, |f, cx| {
            f.set_text(model_id, cx);
        });
        cx.notify();
    }

    fn refresh_models(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_refreshing {
            return;
        }
        let api_key = self.draft.provider(provider).api_key;
        self.is_refreshing = true;
        self.error_message = None;
        self.status_message = Some(format!("Fetching {} models...", provider.display_name()));
        cx.notify();

        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let result = fetch_provider_models(provider, &api_key);
            let _ = tx.send_blocking(result);
        });

        cx.spawn_in(window, async move |this, cx| {
            if let Ok(result) = rx.recv().await {
                let _ = this.update_in(cx, |win, _window, cx| {
                    win.is_refreshing = false;
                    match result {
                        Ok(models) => {
                            let count = models.len();
                            if provider == Provider::OpenRouter {
                                win.draft.openrouter_catalog = models;
                            } else {
                                win.draft.provider_models.insert(provider, models);
                            }
                            win.status_message =
                                Some(format!("Loaded {count} {} models", provider.display_name()));
                            win.error_message = None;
                        }
                        Err(err) => {
                            win.status_message = None;
                            win.error_message = Some(err);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn save_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Ensure active_provider points to a configured provider if possible
        if !self.draft.has_key(self.draft.active_provider) {
            for p in Provider::ALL {
                if self.draft.has_key(p) {
                    self.draft.active_provider = p;
                    break;
                }
            }
        }

        let new_settings = self.draft.clone();
        let save_res = self.store.update(cx, |store, cx| {
            store.update_and_save(new_settings, cx)
        });

        match save_res {
            Ok(()) => {
                window.remove_window();
            }
            Err(err) => {
                self.error_message = Some(err);
                cx.notify();
            }
        }
    }

    fn openrouter_families(&self) -> Vec<String> {
        let mut set = BTreeSet::new();
        for m in self.draft.models_for_provider(Provider::OpenRouter) {
            if !m.family.is_empty() {
                set.insert(m.family);
            }
        }
        let mut out = vec!["all".to_string()];
        out.extend(set);
        out
    }

    fn filtered_openrouter_models(&self, cx: &Context<Self>) -> Vec<CatalogModel> {
        let query = self.openrouter_search.read(cx).text().trim().to_lowercase();
        let family = self.openrouter_family.as_str();
        self.draft
            .models_for_provider(Provider::OpenRouter)
            .into_iter()
            .filter(|m| family == "all" || m.family == family)
            .filter(|m| {
                query.is_empty()
                    || m.label.to_lowercase().contains(&query)
                    || m.id.to_lowercase().contains(&query)
            })
            .take(150)
            .collect()
    }

    fn render_provider_sidebar(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tabs = Vec::new();
        for (idx, provider) in Provider::ALL.iter().copied().enumerate() {
            let is_selected = self.selected_tab == provider;
            let has_key = self.draft.has_key(provider);
            let is_active = self.draft.active_provider == provider && has_key;

            tabs.push(
                div()
                    .id(("settings-provider-tab", idx))
                    .w_full()
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if is_selected {
                        theme.surface_active
                    } else {
                        theme.sidebar_bg
                    })
                    .border_1()
                    .border_color(if is_selected {
                        theme.accent.opacity(0.65)
                    } else {
                        theme.sidebar_bg
                    })
                    .hover(move |s| {
                        if !is_selected {
                            s.bg(theme.surface_hover)
                        } else {
                            s
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.switch_tab(provider, cx);
                    }))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .w(px(8.0))
                                    .h(px(8.0))
                                    .rounded(px(4.0))
                                    .bg(if has_key {
                                        theme.checkbox_done
                                    } else {
                                        theme.border
                                    }),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(if is_selected {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if is_selected {
                                        theme.heading
                                    } else {
                                        theme.text
                                    })
                                    .child(provider.display_name()),
                            ),
                    )
                    .when(is_active, |el| {
                        el.child(
                            div()
                                .px(px(6.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .bg(theme.accent.opacity(0.2))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.accent)
                                .child("Active"),
                        )
                    }),
            );
        }

        div()
            .w(px(196.0))
            .h_full()
            .flex_shrink_0()
            .p(px(12.0))
            .bg(theme.sidebar_bg)
            .border_r_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .px(px(6.0))
                    .pb(px(6.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child("AI PROVIDERS"),
            )
            .children(tabs)
    }

    fn render_model_picker(
        &self,
        provider: Provider,
        has_key: bool,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected_model = self.draft.provider(provider).selected_model;

        if !has_key {
            return div()
                .flex_1()
                .w_full()
                .p(px(16.0))
                .rounded(px(8.0))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border_subtle)
                .flex()
                .flex_col()
                .justify_center()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child("Model Selection"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(format!(
                            "Enter an API key for {} above to select a model.",
                            provider.display_name()
                        )),
                )
                .into_any_element();
        }

        let is_openrouter = provider == Provider::OpenRouter;
        let models = if is_openrouter {
            self.filtered_openrouter_models(cx)
        } else {
            self.draft.models_for_provider(provider)
        };

        let model_rows: Vec<AnyElement> = models
            .into_iter()
            .enumerate()
            .map(|(idx, m)| {
                let is_chosen = m.id == selected_model;
                let id_for_click = m.id.clone();
                div()
                    .id(("model-opt", idx))
                    .w_full()
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .bg(if is_chosen {
                        theme.surface_active
                    } else {
                        theme.code_bg
                    })
                    .border_1()
                    .border_color(if is_chosen {
                        theme.accent.opacity(0.75)
                    } else {
                        theme.border_subtle
                    })
                    .hover(move |s| {
                        if !is_chosen {
                            s.bg(theme.surface_hover)
                        } else {
                            s
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_model(provider, id_for_click.clone(), cx);
                    }))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(if is_chosen {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if is_chosen {
                                        theme.heading
                                    } else {
                                        theme.text
                                    })
                                    .child(m.label),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_family(MONO_FONT)
                                    .text_color(theme.text_muted)
                                    .child(m.id),
                            ),
                    )
                    .when(is_chosen, |el| {
                        el.child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.accent)
                                .child("✓"),
                        )
                    })
                    .into_any_element()
            })
            .collect();

        let family_section = if is_openrouter {
            let families = self.openrouter_families();
            let pills: Vec<AnyElement> = families
                .into_iter()
                .enumerate()
                .map(|(idx, fam)| {
                    let is_active = self.openrouter_family == fam;
                    let fam_click = fam.clone();
                    let label = if fam == "all" {
                        "All Families".to_string()
                    } else {
                        fam
                    };
                    div()
                        .id(("or-fam", idx))
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .bg(if is_active {
                            theme.surface_active
                        } else {
                            theme.surface
                        })
                        .border_1()
                        .border_color(if is_active {
                            theme.accent.opacity(0.75)
                        } else {
                            theme.border
                        })
                        .text_xs()
                        .font_weight(if is_active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_active { theme.heading } else { theme.text })
                        .hover(move |s| s.bg(theme.surface_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.openrouter_family = fam_click.clone();
                            this.model_list_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
                            cx.notify();
                        }))
                        .child(label)
                        .into_any_element()
                })
                .collect();

            Some(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child("1. MODEL FAMILY"),
                    )
                    .child(
                        div()
                            .id("or-family-scroll")
                            .w_full()
                            .max_h(px(84.0))
                            .overflow_y_scroll()
                            .track_scroll(&self.family_scroll)
                            .flex()
                            .flex_wrap()
                            .gap(px(4.0))
                            .children(pills),
                    )
                    .child(
                        div()
                            .pt(px(4.0))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child("2. MODEL NAME"),
                    )
                    .child(self.openrouter_search.clone()),
            )
        } else {
            None
        };

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child(if is_openrouter {
                                "OPENROUTER MODEL PICKER"
                            } else {
                                "MODEL PICKER"
                            }),
                    )
                    .child(
                        div()
                            .id("refresh-models-btn")
                            .px(px(9.0))
                            .py(px(3.0))
                            .rounded(px(4.0))
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border)
                            .text_xs()
                            .text_color(theme.text)
                            .when(!self.is_refreshing, |el| {
                                el.cursor_pointer()
                                    .hover(move |s| s.bg(theme.surface_hover))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.refresh_models(provider, window, cx);
                                    }))
                            })
                            .child(if self.is_refreshing {
                                "Refreshing..."
                            } else {
                                "Refresh Models"
                            }),
                    ),
            )
            .when_some(family_section, |el, sec| el.child(sec))
            .child(
                div()
                    .id("model-list-scroll")
                    .flex_1()
                    .min_h(px(130.0))
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.model_list_scroll)
                    .p(px(6.0))
                    .rounded(px(6.0))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .when(model_rows.is_empty(), |el| {
                        el.child(
                            div()
                                .p(px(12.0))
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child("No models match the current filter."),
                        )
                    })
                    .children(model_rows),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("Model ID:"),
                    )
                    .child(div().flex_1().child(self.custom_model_field.clone())),
            )
            .into_any_element()
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_mode(self.theme_mode);
        for field in self.key_fields.values() {
            field.update(cx, |f, _| f.set_theme(theme));
        }
        self.openrouter_search.update(cx, |f, _| f.set_theme(theme));
        self.custom_model_field.update(cx, |f, _| f.set_theme(theme));

        let provider = self.selected_tab;
        let has_key = self.draft.has_key(provider);
        let is_active = self.draft.active_provider == provider && has_key;
        let key_field = self.key_fields.get(&provider).unwrap().clone();
        let is_masked = key_field.read(cx).is_masked();

        div()
            .id("settings-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg)
            .text_color(theme.text)
            .font_family(UI_FONT)
            // Main body
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(self.render_provider_sidebar(theme, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .p(px(18.0))
                            .flex()
                            .flex_col()
                            .gap(px(14.0))
                            // Provider title + Active toggle
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme.heading)
                                            .child(provider.display_name()),
                                    )
                                    .child(
                                        div()
                                            .id("set-active-provider")
                                            .px(px(10.0))
                                            .py(px(4.0))
                                            .rounded(px(5.0))
                                            .bg(if is_active {
                                                theme.accent.opacity(0.2)
                                            } else {
                                                theme.surface
                                            })
                                            .border_1()
                                            .border_color(if is_active {
                                                theme.accent
                                            } else {
                                                theme.border
                                            })
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(if !has_key {
                                                theme.text_muted.opacity(0.45)
                                            } else if is_active {
                                                theme.accent
                                            } else {
                                                theme.text
                                            })
                                            .when(has_key && !is_active, |el| {
                                                el.cursor_pointer()
                                                    .hover(move |s| s.bg(theme.surface_hover))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.draft.active_provider = provider;
                                                        cx.notify();
                                                    }))
                                            })
                                            .child(if is_active {
                                                "✓ Active for ASD-STE100"
                                            } else {
                                                "Use as Active Provider"
                                            }),
                                    ),
                            )
                            // API Key block
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text_muted)
                                            .child("API KEY"),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(div().flex_1().child(key_field.clone()))
                                            .child(
                                                div()
                                                    .id("toggle-key-mask")
                                                    .px(px(9.0))
                                                    .py(px(6.0))
                                                    .rounded(px(5.0))
                                                    .bg(theme.surface)
                                                    .border_1()
                                                    .border_color(theme.border)
                                                    .text_xs()
                                                    .text_color(theme.text)
                                                    .cursor_pointer()
                                                    .hover(move |s| s.bg(theme.surface_hover))
                                                    .on_click({
                                                        let kf = key_field.clone();
                                                        cx.listener(move |_, _, _, cx| {
                                                            kf.update(cx, |f, cx| {
                                                                let m = !f.is_masked();
                                                                f.set_masked(m, cx);
                                                            });
                                                            cx.notify();
                                                        })
                                                    })
                                                    .child(if is_masked { "Show" } else { "Hide" }),
                                            )
                                            .child(
                                                div()
                                                    .id("clear-key-btn")
                                                    .px(px(9.0))
                                                    .py(px(6.0))
                                                    .rounded(px(5.0))
                                                    .bg(theme.surface)
                                                    .border_1()
                                                    .border_color(theme.border)
                                                    .text_xs()
                                                    .text_color(if has_key {
                                                        theme.error_text
                                                    } else {
                                                        theme.text_muted.opacity(0.45)
                                                    })
                                                    .when(has_key, |el| {
                                                        let kf = key_field.clone();
                                                        el.cursor_pointer()
                                                            .hover(move |s| s.bg(theme.surface_hover))
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    kf.update(cx, |f, cx| {
                                                                        f.set_text("", cx);
                                                                    });
                                                                    if let Some(p) =
                                                                        this.draft.providers.get_mut(&provider)
                                                                    {
                                                                        p.api_key.clear();
                                                                    }
                                                                    cx.notify();
                                                                },
                                                            ))
                                                    })
                                                    .child("Clear"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child("Encrypted locally via Windows DPAPI for your Windows account."),
                                    ),
                            )
                            // Model Picker block
                            .child(self.render_model_picker(provider, has_key, theme, cx)),
                    ),
            )
            // Footer
            .child(
                div()
                    .w_full()
                    .px(px(16.0))
                    .py(px(10.0))
                    .bg(theme.surface)
                    .border_t_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .text_xs()
                            .text_color(if self.error_message.is_some() {
                                theme.error_text
                            } else {
                                theme.text_muted
                            })
                            .child(
                                self.error_message
                                    .clone()
                                    .or_else(|| self.status_message.clone())
                                    .unwrap_or_else(|| {
                                        let count = Provider::ALL
                                            .iter()
                                            .filter(|&&p| self.draft.has_key(p))
                                            .count();
                                        format!("{count} of 4 providers configured")
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("settings-cancel")
                                    .px(px(14.0))
                                    .py(px(6.0))
                                    .rounded(px(5.0))
                                    .bg(theme.bg)
                                    .border_1()
                                    .border_color(theme.border)
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(theme.surface_hover))
                                    .on_click(cx.listener(|_, _, window, _| {
                                        window.remove_window();
                                    }))
                                    .child("Cancel"),
                            )
                            .child(
                                div()
                                    .id("settings-save")
                                    .px(px(16.0))
                                    .py(px(6.0))
                                    .rounded(px(5.0))
                                    .bg(theme.accent)
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui::rgb(0xffffff))
                                    .cursor_pointer()
                                    .hover(move |s| s.opacity(0.9))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_and_close(window, cx);
                                    }))
                                    .child("Save"),
                            ),
                    ),
            )
    }
}
