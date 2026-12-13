use crate::llm::fetch_provider_models;
use crate::settings::{
    AppSettings, CatalogModel, Provider, SettingsModel, TaleFlareRoute, default_tf_exe_path,
};
use crate::text_field::{TextField, TextFieldEvent};
use crate::theme::{Theme, ThemeMode};
use gpui::{
    AnyElement, Context, Entity, FocusHandle, Focusable, FontWeight, IntoElement, Render,
    ScrollHandle, Subscription, Window, div, prelude::*, px,
};
use std::collections::{BTreeSet, HashMap};

const UI_FONT: &str = ".SystemUIFont";
const MONO_FONT: &str = "Consolas";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsTab {
    Provider(Provider),
    TaleFlare,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TaleFlarePickerTarget {
    Writer,
    Planner,
}

pub struct SettingsWindow {
    focus_handle: FocusHandle,
    store: Entity<SettingsModel>,
    draft: AppSettings,
    selected_tab: SettingsTab,
    openrouter_family: String,
    key_fields: HashMap<Provider, Entity<TextField>>,
    openrouter_search: Entity<TextField>,
    custom_model_field: Entity<TextField>,
    // TaleFlare fields
    tf_exe_field: Entity<TextField>,
    tf_writer_field: Entity<TextField>,
    tf_planner_field: Entity<TextField>,
    tf_audience_field: Entity<TextField>,
    tf_goal_field: Entity<TextField>,
    tf_tone_field: Entity<TextField>,
    tf_facts_field: Entity<TextField>,
    tf_picker_target: TaleFlarePickerTarget,
    tf_or_family: String,
    tf_or_search: Entity<TextField>,
    tf_family_scroll: ScrollHandle,
    tf_model_scroll: ScrollHandle,
    tf_scroll: ScrollHandle,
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
        let initial_provider = draft.active_provider;
        let selected_tab = SettingsTab::Provider(initial_provider);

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

        let initial_model = draft.provider(initial_provider).selected_model;
        let custom_model_field = cx.new(|cx| {
            TextField::new(initial_model, "Enter custom model ID...", false, theme, cx)
        });
        subs.push(cx.subscribe(&custom_model_field, |this, field, _: &TextFieldEvent, cx| {
            let val = field.read(cx).text().trim().to_string();
            if !val.is_empty()
                && let SettingsTab::Provider(provider) = this.selected_tab
                && let Some(entry) = this.draft.providers.get_mut(&provider)
            {
                entry.selected_model = val;
            }
            cx.notify();
        }));

        // TaleFlare text fields
        let tf = draft.taleflare.clone();
        let tf_exe_field = cx.new(|cx| {
            TextField::new(tf.exe_path, r"C:\storymaker\target\release\tf.exe", false, theme, cx)
        });
        subs.push(cx.subscribe(&tf_exe_field, |this, field, _: &TextFieldEvent, cx| {
            this.draft.taleflare.exe_path = field.read(cx).text().to_string();
            cx.notify();
        }));

        let tf_writer_field = cx.new(|cx| {
            TextField::new(tf.writer_model, "Default: amazon/ergo-1.0", false, theme, cx)
        });
        subs.push(cx.subscribe(&tf_writer_field, |this, field, _: &TextFieldEvent, cx| {
            this.draft.taleflare.writer_model = field.read(cx).text().to_string();
            cx.notify();
        }));

        let tf_planner_field = cx.new(|cx| {
            TextField::new(tf.planner_model, "Optional (Planned route only)", false, theme, cx)
        });
        subs.push(cx.subscribe(&tf_planner_field, |this, field, _: &TextFieldEvent, cx| {
            this.draft.taleflare.planner_model = field.read(cx).text().to_string();
            cx.notify();
        }));

        let tf_audience_field = cx.new(|cx| {
            TextField::new(tf.brief_audience, "e.g. IT managers at mid-size UK firms", false, theme, cx)
        });
        subs.push(cx.subscribe(&tf_audience_field, |this, field, _: &TextFieldEvent, cx| {
            this.draft.taleflare.brief_audience = field.read(cx).text().to_string();
            cx.notify();
        }));

        let tf_goal_field = cx.new(|cx| {
            TextField::new(tf.brief_goal, "e.g. Book a 15-minute product demo", false, theme, cx)
        });
        subs.push(cx.subscribe(&tf_goal_field, |this, field, _: &TextFieldEvent, cx| {
            this.draft.taleflare.brief_goal = field.read(cx).text().to_string();
            cx.notify();
        }));

        let tf_tone_field = cx.new(|cx| {
            TextField::new(tf.brief_tone, "e.g. Confident and plain; British spelling", false, theme, cx)
        });
        subs.push(cx.subscribe(&tf_tone_field, |this, field, _: &TextFieldEvent, cx| {
            this.draft.taleflare.brief_tone = field.read(cx).text().to_string();
            cx.notify();
        }));

        let tf_facts_field = cx.new(|cx| {
            TextField::new(tf.brief_facts, "Extra approved facts the rewrite may state", false, theme, cx)
        });
        subs.push(cx.subscribe(&tf_facts_field, |this, field, _: &TextFieldEvent, cx| {
            this.draft.taleflare.brief_facts = field.read(cx).text().to_string();
            cx.notify();
        }));

        let tf_or_search = cx.new(|cx| {
            TextField::new("", "Filter OpenRouter model name or ID...", false, theme, cx)
        });
        subs.push(cx.subscribe(&tf_or_search, |_, _, _: &TextFieldEvent, cx| {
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
            tf_exe_field,
            tf_writer_field,
            tf_planner_field,
            tf_audience_field,
            tf_goal_field,
            tf_tone_field,
            tf_facts_field,
            tf_picker_target: TaleFlarePickerTarget::Writer,
            tf_or_family: "all".to_string(),
            tf_or_search,
            tf_family_scroll: ScrollHandle::new(),
            tf_model_scroll: ScrollHandle::new(),
            tf_scroll: ScrollHandle::new(),
            _subs: subs,
            model_list_scroll: ScrollHandle::new(),
            family_scroll: ScrollHandle::new(),
            is_refreshing: false,
            status_message: None,
            error_message: None,
            theme_mode,
        }
    }

    fn switch_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        self.selected_tab = tab;
        if let SettingsTab::Provider(provider) = tab {
            let selected_model = self.draft.provider(provider).selected_model;
            self.custom_model_field.update(cx, |f, cx| {
                f.set_text(selected_model, cx);
            });
            self.model_list_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        }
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

    fn filtered_taleflare_openrouter_models(&self, cx: &Context<Self>) -> Vec<CatalogModel> {
        let query = self.tf_or_search.read(cx).text().trim().to_lowercase();
        let family = self.tf_or_family.as_str();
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

    fn apply_taleflare_picked_model(&mut self, model_id: String, cx: &mut Context<Self>) {
        match self.tf_picker_target {
            TaleFlarePickerTarget::Writer => {
                self.draft.taleflare.writer_model = model_id.clone();
                self.tf_writer_field.update(cx, |f, cx| f.set_text(model_id, cx));
            }
            TaleFlarePickerTarget::Planner => {
                self.draft.taleflare.planner_model = model_id.clone();
                self.tf_planner_field.update(cx, |f, cx| f.set_text(model_id, cx));
            }
        }
        cx.notify();
    }

    fn render_provider_sidebar(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tabs = Vec::new();
        for (idx, provider) in Provider::ALL.iter().copied().enumerate() {
            let is_selected = self.selected_tab == SettingsTab::Provider(provider);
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
                        this.switch_tab(SettingsTab::Provider(provider), cx);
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

        let tf_selected = self.selected_tab == SettingsTab::TaleFlare;
        let tf_ready = self.draft.taleflare.exe_exists();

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
                    .pb(px(4.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child("AI PROVIDERS (STE-100)"),
            )
            .children(tabs)
            .child(
                div()
                    .pt(px(12.0))
                    .px(px(6.0))
                    .pb(px(4.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child("SALES ARTICLE CLI"),
            )
            .child(
                div()
                    .id("settings-taleflare-tab")
                    .w_full()
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .bg(if tf_selected {
                        theme.surface_active
                    } else {
                        theme.sidebar_bg
                    })
                    .border_1()
                    .border_color(if tf_selected {
                        theme.accent.opacity(0.65)
                    } else {
                        theme.sidebar_bg
                    })
                    .hover(move |s| {
                        if !tf_selected {
                            s.bg(theme.surface_hover)
                        } else {
                            s
                        }
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.switch_tab(SettingsTab::TaleFlare, cx);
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
                                    .bg(if tf_ready {
                                        theme.checkbox_done
                                    } else {
                                        theme.border
                                    }),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(if tf_selected {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if tf_selected {
                                        theme.heading
                                    } else {
                                        theme.text
                                    })
                                    .child("TaleFlare"),
                            ),
                    ),
            )
    }

    fn render_taleflare_panel(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let exe_ok = self.draft.taleflare.exe_exists();
        let route = self.draft.taleflare.route;
        let has_openrouter_key = self.draft.has_key(Provider::OpenRouter);
        let has_writer = !self.draft.taleflare.writer_model.trim().is_empty();
        let has_planner = !self.draft.taleflare.planner_model.trim().is_empty();
        let picker_target = self.tf_picker_target;
        let active_target_model = match picker_target {
            TaleFlarePickerTarget::Writer => self.draft.taleflare.writer_model.trim(),
            TaleFlarePickerTarget::Planner => self.draft.taleflare.planner_model.trim(),
        };

        let or_picker_section: AnyElement = if has_openrouter_key {
            let families = self.openrouter_families();
            let fam_pills: Vec<AnyElement> = families
                .into_iter()
                .enumerate()
                .map(|(idx, fam)| {
                    let is_active = self.tf_or_family == fam;
                    let fam_click = fam.clone();
                    let label = if fam == "all" {
                        "All Families".to_string()
                    } else {
                        fam
                    };
                    div()
                        .id(("tf-or-fam", idx))
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(4.0))
                        .cursor_pointer()
                        .bg(if is_active {
                            theme.surface_active
                        } else {
                            theme.bg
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
                            this.tf_or_family = fam_click.clone();
                            this.tf_model_scroll
                                .set_offset(gpui::point(px(0.0), px(0.0)));
                            cx.notify();
                        }))
                        .child(label)
                        .into_any_element()
                })
                .collect();

            let models = self.filtered_taleflare_openrouter_models(cx);
            let model_rows: Vec<AnyElement> = models
                .into_iter()
                .enumerate()
                .map(|(idx, m)| {
                    let is_chosen = !active_target_model.is_empty() && m.id == active_target_model;
                    let id_for_click = m.id.clone();
                    div()
                        .id(("tf-or-model", idx))
                        .w_full()
                        .px(px(9.0))
                        .py(px(6.0))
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
                            this.apply_taleflare_picked_model(id_for_click.clone(), cx);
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

            let target_btn = |id: &'static str, label: &'static str, target: TaleFlarePickerTarget| {
                let active = picker_target == target;
                div()
                    .id(id)
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .bg(if active {
                        theme.surface_active
                    } else {
                        theme.bg
                    })
                    .border_1()
                    .border_color(if active { theme.accent } else { theme.border })
                    .text_xs()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active { theme.heading } else { theme.text })
                    .hover(move |s| s.bg(theme.surface_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tf_picker_target = target;
                        cx.notify();
                    }))
                    .child(label)
            };

            div()
                .w_full()
                .pt(px(6.0))
                .border_t_1()
                .border_color(theme.border_subtle)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text_muted)
                                        .child("PICK FROM OPENROUTER:"),
                                )
                                .child(target_btn(
                                    "tf-target-writer",
                                    "For Writer",
                                    TaleFlarePickerTarget::Writer,
                                ))
                                .child(target_btn(
                                    "tf-target-planner",
                                    "For Planner",
                                    TaleFlarePickerTarget::Planner,
                                )),
                        )
                        .child(
                            div()
                                .id("tf-refresh-or-models")
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .bg(theme.bg)
                                .border_1()
                                .border_color(theme.border)
                                .text_xs()
                                .text_color(theme.text)
                                .when(!self.is_refreshing, |el| {
                                    el.cursor_pointer()
                                        .hover(move |s| s.bg(theme.surface_hover))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.refresh_models(Provider::OpenRouter, window, cx);
                                        }))
                                })
                                .child(if self.is_refreshing {
                                    "Refreshing..."
                                } else {
                                    "Refresh Models"
                                }),
                        ),
                )
                .child(
                    div()
                        .id("tf-or-family-scroll")
                        .w_full()
                        .max_h(px(74.0))
                        .overflow_y_scroll()
                        .track_scroll(&self.tf_family_scroll)
                        .flex()
                        .flex_wrap()
                        .gap(px(4.0))
                        .children(fam_pills),
                )
                .child(self.tf_or_search.clone())
                .child(
                    div()
                        .id("tf-or-model-list")
                        .w_full()
                        .h(px(170.0))
                        .overflow_y_scroll()
                        .track_scroll(&self.tf_model_scroll)
                        .p(px(5.0))
                        .rounded(px(6.0))
                        .bg(theme.bg)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .when(model_rows.is_empty(), |el| {
                            el.child(
                                div()
                                    .p(px(10.0))
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child("No OpenRouter models match the current filter."),
                            )
                        })
                        .children(model_rows),
                )
                .into_any_element()
        } else {
            div()
                .pt(px(4.0))
                .text_xs()
                .text_color(theme.text_muted)
                .child("Tip: Save an OpenRouter API key in the OpenRouter tab to browse and pick models by family here.")
                .into_any_element()
        };

        let route_btn = |id: &'static str, r: TaleFlareRoute, active: bool| {
            div()
                .id(id)
                .px(px(12.0))
                .py(px(5.0))
                .rounded(px(5.0))
                .cursor_pointer()
                .bg(if active {
                    theme.surface_active
                } else {
                    theme.surface
                })
                .border_1()
                .border_color(if active {
                    theme.accent
                } else {
                    theme.border
                })
                .text_xs()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active { theme.heading } else { theme.text })
                .hover(move |s| s.bg(theme.surface_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.draft.taleflare.route = r;
                    cx.notify();
                }))
                .child(r.display_name())
        };

        div()
            .id("tf-settings-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.tf_scroll)
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            // Header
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
                            .child("TaleFlare — Sales Article Mode"),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(4.0))
                            .bg(if exe_ok {
                                theme.checkbox_done.opacity(0.18)
                            } else {
                                theme.warning_bg
                            })
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if exe_ok {
                                theme.checkbox_done
                            } else {
                                theme.warning_text
                            })
                            .child(if exe_ok {
                                "✓ tf.exe found"
                            } else {
                                "tf.exe not found"
                            }),
                    ),
            )
            // Executable path
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child("TALEFLARE EXECUTABLE PATH"),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().flex_1().child(self.tf_exe_field.clone()))
                            .child(
                                div()
                                    .id("tf-reset-exe")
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
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let def = default_tf_exe_path();
                                        this.draft.taleflare.exe_path = def.clone();
                                        this.tf_exe_field.update(cx, |f, cx| f.set_text(def, cx));
                                        cx.notify();
                                    }))
                                    .child("Default"),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child("Keys are managed by TaleFlare itself (`tf.exe key OPENROUTER_API_KEY` or `CLAUDE_API_KEY`)."),
                    ),
            )
            // Route selector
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
                            .child("REWRITE ROUTE"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(route_btn("tf-route-classic", TaleFlareRoute::Classic, route == TaleFlareRoute::Classic))
                            .child(route_btn("tf-route-planned", TaleFlareRoute::Planned, route == TaleFlareRoute::Planned))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(match route {
                                        TaleFlareRoute::Classic => "Single writer model rewrite (fast default).",
                                        TaleFlareRoute::Planned => "Planner model creates an outline first, then writer drafts.",
                                    }),
                            ),
                    ),
            )
            // Optional model overrides
            .child(
                div()
                    .w_full()
                    .p(px(12.0))
                    .rounded(px(6.0))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child("MODEL OVERRIDES (OPTIONAL — BLANK USES TALEFLARE DEFAULTS)"),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(div().text_xs().text_color(theme.text).child("Writer Model (--writer)"))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(div().flex_1().child(self.tf_writer_field.clone()))
                                    .child(
                                        div()
                                            .id("tf-clear-writer")
                                            .px(px(8.0))
                                            .py(px(6.0))
                                            .rounded(px(5.0))
                                            .bg(theme.bg)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_xs()
                                            .text_color(if has_writer {
                                                theme.text
                                            } else {
                                                theme.text_muted.opacity(0.4)
                                            })
                                            .when(has_writer, |el| {
                                                el.cursor_pointer()
                                                    .hover(move |s| s.bg(theme.surface_hover))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.draft.taleflare.writer_model.clear();
                                                        this.tf_writer_field
                                                            .update(cx, |f, cx| f.set_text("", cx));
                                                        cx.notify();
                                                    }))
                                            })
                                            .child("Clear"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(if route == TaleFlareRoute::Planned {
                                        theme.text
                                    } else {
                                        theme.text_muted
                                    })
                                    .child("Planner Model (--planner — Planned route only)"),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(div().flex_1().child(self.tf_planner_field.clone()))
                                    .child(
                                        div()
                                            .id("tf-clear-planner")
                                            .px(px(8.0))
                                            .py(px(6.0))
                                            .rounded(px(5.0))
                                            .bg(theme.bg)
                                            .border_1()
                                            .border_color(theme.border)
                                            .text_xs()
                                            .text_color(if has_planner {
                                                theme.text
                                            } else {
                                                theme.text_muted.opacity(0.4)
                                            })
                                            .when(has_planner, |el| {
                                                el.cursor_pointer()
                                                    .hover(move |s| s.bg(theme.surface_hover))
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.draft.taleflare.planner_model.clear();
                                                        this.tf_planner_field
                                                            .update(cx, |f, cx| f.set_text("", cx));
                                                        cx.notify();
                                                    }))
                                            })
                                            .child("Clear"),
                                    ),
                            ),
                    )
                    .child(or_picker_section),
            )
            // Optional Brief fields
            .child(
                div()
                    .w_full()
                    .p(px(12.0))
                    .rounded(px(6.0))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child("OPTIONAL BRIEF (PASSED VIA --brief WHEN NON-EMPTY)"),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(div().text_xs().text_color(theme.text).child("Audience"))
                            .child(self.tf_audience_field.clone()),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(div().text_xs().text_color(theme.text).child("Goal and call to action"))
                            .child(self.tf_goal_field.clone()),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(div().text_xs().text_color(theme.text).child("Tone"))
                            .child(self.tf_tone_field.clone()),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(div().text_xs().text_color(theme.text).child("Facts sheet"))
                            .child(self.tf_facts_field.clone()),
                    ),
            )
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
        self.tf_exe_field.update(cx, |f, _| f.set_theme(theme));
        self.tf_writer_field.update(cx, |f, _| f.set_theme(theme));
        self.tf_planner_field.update(cx, |f, _| f.set_theme(theme));
        self.tf_audience_field.update(cx, |f, _| f.set_theme(theme));
        self.tf_goal_field.update(cx, |f, _| f.set_theme(theme));
        self.tf_tone_field.update(cx, |f, _| f.set_theme(theme));
        self.tf_facts_field.update(cx, |f, _| f.set_theme(theme));
        self.tf_or_search.update(cx, |f, _| f.set_theme(theme));

        let right_panel: AnyElement = match self.selected_tab {
            SettingsTab::TaleFlare => self.render_taleflare_panel(theme, cx).into_any_element(),
            SettingsTab::Provider(provider) => {
                let has_key = self.draft.has_key(provider);
                let is_active = self.draft.active_provider == provider && has_key;
                let key_field = self.key_fields.get(&provider).unwrap().clone();
                let is_masked = key_field.read(cx).is_masked();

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
                    .child(self.render_model_picker(provider, has_key, theme, cx))
                    .into_any_element()
            }
        };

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
                    .child(right_panel),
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
