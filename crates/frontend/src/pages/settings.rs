use crate::ui::{dialog_width, ui_len};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme, Disableable as _, Sizable, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariant, ButtonVariants as _},
    checkbox::Checkbox,
    h_flex,
    input::{Input, InputState},
    scroll::ScrollableElement,
    switch::Switch,
    v_flex,
};
use gpui_kit::{App, Context, Focusable as _, IntoElement, SharedString, Window, div, prelude::*};
use launcher_auth::providers::{
    AuthProviderConfig, ELYBY_REGISTRATION_REDIRECT, ElyByAuthProvider, TGAuthProvider,
};
use launcher_bridge::{
    BackendFetchState, JvmGcOpts, LauncherSettingsView, MessageToBackend, NotificationLevel,
};
use launcher_build_config::launcher_name;
use launcher_i18n as t;
use url::Url;

use super::common::{
    backend_display_name, backend_display_names, fetch_state_color, fetch_state_label, group,
    group_box, muted, open_path, page_header, provider_label, row_divider, setting_row, status_dot,
};
use super::instances::InstancesPage;

const CONTENT_MAX_WIDTH: f32 = 720.0;

fn page(title: &'static str, cx: &App) -> gpui_kit::Div {
    v_flex()
        .w_full()
        .max_w(ui_len(CONTENT_MAX_WIDTH))
        .px_8()
        .pt_6()
        .pb_8()
        .gap_6()
        .child(page_header(title, cx))
}

fn scroll(content: gpui_kit::Div) -> impl IntoElement {
    v_flex().size_full().overflow_y_scrollbar().child(content)
}

impl InstancesPage {
    fn render_kiwi_runtime_defaults(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let settings = self.data.settings.clone();
        let sender = self.data.backend_sender.clone();
        let notifications = self.data.notifications.clone();
        let memory = self.kiwi_memory_input.clone();
        let java = self.java_path_input.clone();
        let jvm = self.jvm_opts_input.clone();
        let gc_options = [JvmGcOpts::Default, JvmGcOpts::G1GC, JvmGcOpts::None];
        let selected = gc_options
            .iter()
            .position(|choice| *choice == settings.read(cx).settings.kiwi_runtime.jvm_gc_opts)
            .unwrap_or(0);
        let gc = super::common::segmented(
            "kiwi-default-gc",
            ["Авто", "G1GC", "Без параметров"].map(str::to_string),
            selected,
            {
                let settings = settings.clone();
                let sender = sender.clone();
                move |index, _, cx| {
                    if let Some(choice) = gc_options.get(index) {
                        let mut view = settings.read(cx).settings.clone();
                        view.kiwi_runtime.jvm_gc_opts = *choice;
                        sender.send(MessageToBackend::SetLauncherSettings(view));
                    }
                }
            },
        );
        let save = Button::new("kiwi-save-runtime")
            .outline()
            .label("Сохранить параметры запуска")
            .on_click(move |_, _, cx| {
                let value = memory.read(cx).value();
                let xmx_mb = if value.trim().is_empty() {
                    None
                } else if let Ok(value) = value.trim().parse::<u64>()
                    && value >= 1024
                {
                    Some(value)
                } else {
                    notifications.update(cx, |entries, cx| {
                        entries.push(
                            NotificationLevel::Error,
                            "Укажи объём памяти целым числом от 1024 МБ.",
                            cx,
                        );
                    });
                    return;
                };
                let java_path = java.read(cx).value().trim().to_string();
                let jvm_opts = jvm.read(cx).value().trim().to_string();
                let mut view = settings.read(cx).settings.clone();
                view.kiwi_runtime.xmx_mb = xmx_mb;
                view.kiwi_runtime.java_path = (!java_path.is_empty()).then_some(java_path);
                view.kiwi_runtime.jvm_opts = (!jvm_opts.is_empty()).then_some(jvm_opts);
                sender.send(MessageToBackend::SetLauncherSettings(view));
                notifications.update(cx, |entries, cx| {
                    entries.push(
                        NotificationLevel::Info,
                        "Параметры будут применены при установке сборки.",
                        cx,
                    );
                });
            });
        group("Параметры запуска", cx).child(
            group_box(cx)
                .p_4()
                .gap_3()
                .child(div().text_sm().child("Память (МБ)"))
                .child(Input::new(&self.kiwi_memory_input).small())
                .child(div().text_sm().child("Путь к Java 17"))
                .child(Input::new(&self.java_path_input).small())
                .child(div().text_sm().child(t::instances::jvm_gc_opts_title()))
                .child(gc)
                .child(div().text_sm().child(t::instances::jvm_opts()))
                .child(Input::new(&self.jvm_opts_input).small())
                .child(save),
        )
    }

    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self.data.settings.read(cx).settings.clone();
        let sender = self.data.backend_sender.clone();
        let save = {
            let sender = sender.clone();
            move |settings: LauncherSettingsView| {
                sender.send(MessageToBackend::SetLauncherSettings(settings))
            }
        };
        let launcher_dir = self.data.launcher_dir.clone();
        let notifications = self.data.notifications.clone();

        let auto_update = {
            let settings_entity = self.data.settings.clone();
            let save = save.clone();
            Checkbox::new("auto-update-launcher")
                .accessibility_label(t::settings::auto_update_launcher())
                .checked(settings.auto_update_launcher)
                .on_click(move |checked, _, cx| {
                    let mut settings = settings_entity.read(cx).settings.clone();
                    settings.auto_update_launcher = *checked;
                    save(settings);
                })
        };
        let hide_after_launch = {
            let save = save.clone();
            let settings = settings.clone();
            Switch::new("hide-after-launch")
                .checked(settings.hide_window_after_launch)
                .on_click(move |checked, _, _| {
                    save(LauncherSettingsView {
                        hide_window_after_launch: *checked,
                        ..settings.clone()
                    })
                })
        };
        let hide_usernames = {
            let save = save.clone();
            let settings = settings.clone();
            Switch::new("hide-usernames")
                .checked(settings.hide_usernames_in_cards)
                .on_click(move |checked, _, _| {
                    save(LauncherSettingsView {
                        hide_usernames_in_cards: *checked,
                        ..settings.clone()
                    })
                })
        };
        let languages = [
            ("en", t::settings::language_english()),
            ("ru", t::settings::language_russian()),
        ];
        let language = {
            let save = save.clone();
            let settings = settings.clone();
            let selected = languages
                .iter()
                .position(|(code, _)| settings.language == *code)
                .unwrap_or(0);
            super::common::segmented(
                "language",
                languages.iter().map(|(_, label)| label.to_string()),
                selected,
                move |index, _, _| {
                    if let Some((code, _)) = languages.get(index) {
                        save(LauncherSettingsView {
                            language: code.to_string(),
                            ..settings.clone()
                        })
                    }
                },
            )
        };
        let open_dir = Button::new("open-launcher-directory")
            .small()
            .outline()
            .icon(IconName::FolderOpen)
            .label(t::common::open())
            .on_click(move |_, _, cx| {
                if let Err(err) = open_path(&launcher_dir) {
                    notifications.update(cx, |entries, cx| {
                        entries.push(
                            NotificationLevel::Error,
                            t::notifications::failed_open_launcher_directory(err.to_string()),
                            cx,
                        );
                    });
                }
            });
        let delete_all = Button::new("delete-all-launcher-data")
            .small()
            .danger()
            .label(t::settings::delete_all_data())
            .on_click(move |_, window, cx| {
                let sender = sender.clone();
                window.open_alert_dialog(cx, move |alert, _, _| {
                    let sender = sender.clone();
                    alert
                        .title(t::settings::delete_all_data_title())
                        .description(t::settings::delete_all_data_desc())
                        .ok_text(t::settings::delete_all_data())
                        .ok_variant(ButtonVariant::Danger)
                        .show_cancel(true)
                        .cancel_text(t::common::cancel())
                        .on_ok(move |_, _, _| {
                            sender.send(MessageToBackend::DeleteAllLauncherData);
                            true
                        })
                });
            });

        let runtime = match self
            .selected_instance()
            .and_then(|handle| self.find_instance(handle, cx))
        {
            Some(instance) => self.runtime_tab(&instance, cx),
            None => self.render_kiwi_runtime_defaults(cx),
        };
        scroll(
            page(t::common::settings(), cx)
                .child(
                    group(t::settings::launcher_updates(), cx).child(group_box(cx).child(
                        setting_row(
                            t::settings::auto_update_launcher(),
                            Some(t::settings::auto_update_launcher_description().into()),
                            auto_update,
                            cx,
                        ),
                    )),
                )
                .child(runtime)
                .child(
                    group(t::settings::general(), cx).child(
                        group_box(cx)
                            .child(setting_row(
                                t::settings::hide_after_launch_title(),
                                Some(t::settings::hide_after_launch_desc().into()),
                                hide_after_launch,
                                cx,
                            ))
                            .child(row_divider(cx))
                            .child(setting_row(
                                t::settings::hide_usernames_title(),
                                Some(t::settings::hide_usernames_desc().into()),
                                hide_usernames,
                                cx,
                            ))
                            .child(row_divider(cx))
                            .child(setting_row(
                                t::settings::language_title(),
                                None,
                                language,
                                cx,
                            )),
                    ),
                )
                .child(
                    group(t::settings::storage(), cx).child(
                        group_box(cx)
                            .child(setting_row(
                                t::instances::open_launcher_directory(),
                                None,
                                open_dir,
                                cx,
                            ))
                            .child(row_divider(cx))
                            .child(setting_row(
                                t::settings::delete_all_data_title(),
                                Some(t::settings::delete_all_data_desc().into()),
                                delete_all,
                                cx,
                            )),
                    ),
                )
                .child(
                    group(t::settings::shortcuts(), cx).child(
                        group_box(cx)
                            .child(shortcut_row(t::palette::title(), "cmd-k", "ctrl-k", cx))
                            .child(row_divider(cx))
                            .child(shortcut_row(t::common::refresh(), "cmd-r", "ctrl-r", cx))
                            .child(row_divider(cx))
                            .child(shortcut_row(t::common::settings(), "cmd-,", "ctrl-,", cx)),
                    ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "{} {}",
                            launcher_name(),
                            launcher_build_config::version().unwrap_or("dev")
                        )),
                ),
        )
    }

    pub(super) fn render_kiwi_accounts(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self
            .data
            .accounts
            .read(cx)
            .accounts
            .iter()
            .find(|account| account.selected)
            .cloned();
        let sender = self.data.backend_sender.clone();
        let authorize = Button::new("sign-in-elyby")
            .accessibility_label("Авторизоваться на Ely.by")
            .w_full()
            .h(ui_len(32.0))
            .ghost()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .size(ui_len(23.0))
                            .rounded_sm()
                            .bg(gpui_kit::rgb(0x00875c))
                            .text_color(gpui_kit::white())
                            .font_bold()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child("E"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .child("Авторизоваться на Ely.by"),
                    ),
            )
            .on_click(cx.listener(|page, _, window, cx| page.open_elyby_login(window, cx)));

        scroll(
            page("Аккаунт", cx)
                .when_some(active, |this, account| {
                    let key = account.key.clone();
                    let name = account.data.user_info.username.clone();
                    let sender = sender.clone();
                    this.child(
                        group_box(cx).p_3().child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(super::common::avatar(&name))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_semibold()
                                                .truncate()
                                                .child(name.clone()),
                                        )
                                        .child(muted(provider_label(&account.provider), cx)),
                                )
                                .child(
                                    Button::new("kiwi-logout")
                                        .small()
                                        .outline()
                                        .label("Выйти")
                                        .on_click(move |_, window, cx| {
                                            let key = key.clone();
                                            let sender = sender.clone();
                                            confirm_remove(name.clone(), window, cx, move || {
                                                sender.send(MessageToBackend::RemoveAccount(
                                                    key.clone(),
                                                ));
                                            });
                                        }),
                                ),
                        ),
                    )
                })
                .child(
                    div()
                        .rounded_sm()
                        .border_1()
                        .border_color(gpui_kit::rgb(0x64696a))
                        .bg(gpui_kit::rgb(0x494e4e))
                        .child(authorize),
                )
                .child(
                    group("Вход по нику", cx).child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .child(Input::new(&self.offline_nickname_input).small()),
                            )
                            .child(
                                Button::new("add-offline")
                                    .small()
                                    .outline()
                                    .label("Войти")
                                    .on_click(cx.listener(|page, _, window, cx| {
                                        page.add_offline(window, cx)
                                    })),
                            ),
                    ),
                )
                .child(
                    Button::new("add-account-advanced")
                        .small()
                        .ghost()
                        .label("Дополнительно")
                        .on_click(cx.listener(|page, _, window, cx| {
                            page.open_advanced_accounts(window, cx)
                        })),
                ),
        )
    }

    pub(super) fn open_elyby_login(&self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.data.settings.clone();
        let sender = self.data.backend_sender.clone();
        let start = {
            let sender = sender.clone();
            move |client_id: String| {
                sender.send(MessageToBackend::StartAddAccount(
                    AuthProviderConfig::ElyBy(ElyByAuthProvider::new(client_id)),
                ));
            }
        };
        let configured = settings
            .read(cx)
            .settings
            .elyby_client_id
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .or(launcher_build_config::LAUNCHER_ELYBY_CLIENT_ID);
        if let Some(client_id) = configured {
            start(client_id.trim().to_owned());
            return;
        }

        let client_id =
            cx.new(|cx| InputState::new(window, cx).placeholder("Client ID приложения Ely.by"));
        window.open_dialog(cx, move |dialog, window, _| {
            let client_id = client_id.clone();
            let settings = settings.clone();
            let sender = sender.clone();
            let start = start.clone();
            dialog.w(dialog_width(window, 370.0)).title("Настройка Ely.by").child(
                v_flex()
                    .gap_3()
                    .child(div().text_sm().child("Укажи идентификатор настольного приложения. При регистрации укажи этот адрес возврата."))
                    .child(div().text_sm().child(ELYBY_REGISTRATION_REDIRECT))
                    .child(Input::new(&client_id).small())
                    .child(
                        Button::new("submit-elyby-login")
                            .primary()
                            .label("Продолжить в браузере")
                            .on_click(move |_, window, cx| {
                                let id = client_id.read(cx).value().trim().to_string();
                                if id.is_empty() || id.contains(['/', ':']) {
                                    return;
                                }
                                let mut view = settings.read(cx).settings.clone();
                                view.elyby_client_id = Some(id.clone());
                                sender.send(MessageToBackend::SetLauncherSettings(view));
                                start(id);
                                window.close_dialog(cx);
                            }),
                    )
                    .child(Button::new("register-elyby-client")
                        .ghost()
                        .label("Создать приложение в Ely.by")
                        .on_click(|_, _, _| {
                            let _ = open::that_detached("https://account.ely.by/dev/applications/new");
                        })),
            )
        });
    }

    fn open_advanced_accounts(&self, window: &mut Window, cx: &mut App) {
        let sender = self.data.backend_sender.clone();
        let telegram = self.telegram_base_url_input.clone();
        window.open_dialog(cx, move |dialog, window, _| {
            let telegram_sender = sender.clone();
            let telegram = telegram.clone();
            dialog
                .w(dialog_width(window, 370.0))
                .title(t::accounts::advanced_section())
                .child(
                    v_flex().gap_4().child(
                        v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .child(t::providers::telegram()),
                            )
                            .child(Input::new(&telegram).small())
                            .child(
                                Button::new("add-telegram")
                                    .small()
                                    .outline()
                                    .label(t::accounts::add_telegram())
                                    .on_click({
                                        let telegram = telegram.clone();
                                        move |_, window, cx| {
                                            let auth_base_url =
                                                telegram.read(cx).value().trim().to_string();
                                            if auth_base_url.is_empty() {
                                                return;
                                            }
                                            telegram_sender.send(
                                                MessageToBackend::StartAddAccount(
                                                    AuthProviderConfig::Telegram(TGAuthProvider {
                                                        auth_base_url,
                                                    }),
                                                ),
                                            );
                                            window.close_dialog(cx);
                                        }
                                    }),
                            ),
                    ),
                )
        });
    }

    pub(super) fn add_offline(&self, window: &mut Window, cx: &mut App) {
        let input = self.offline_nickname_input.clone();
        let value = input.read(cx).value().trim().to_string();
        if value.is_empty() {
            return;
        }
        self.data
            .backend_sender
            .send(MessageToBackend::SubmitOfflineNickname(value));
        input.update(cx, |input, cx| input.set_value("", window, cx));
    }

    pub(super) fn add_backend(&self, window: &mut Window, cx: &mut App) {
        let input = self.backend_url_input.clone();
        let value = input.read(cx).value().trim().to_string();
        let Ok(url) = Url::parse(&value) else {
            return;
        };
        if !matches!(url.scheme(), "http" | "https") {
            return;
        }
        self.data
            .backend_sender
            .send(MessageToBackend::AddBackendUrl(url));
        input.update(cx, |input, cx| input.set_value("", window, cx));
    }

    pub(super) fn render_backends(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let backends = self.data.backends.read(cx).backends.clone();
        let names = backend_display_names(&backends);
        let sender = self.data.backend_sender.clone();
        let value = self.backend_url_input.read(cx).value().trim().to_string();
        let valid = Url::parse(&value)
            .ok()
            .is_some_and(|url| matches!(url.scheme(), "http" | "https"));
        let editing = self
            .backend_url_input
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);
        let show_error = !value.is_empty() && !valid && !editing;

        let mut rows = Vec::new();
        for (index, backend) in backends.iter().enumerate() {
            if index > 0 {
                rows.push(row_divider(cx));
            }
            let title = names
                .get(backend.url.as_str())
                .cloned()
                .unwrap_or_else(|| backend_display_name(&backend.url, false));
            let color = fetch_state_color(&backend.fetch_state, cx);
            let origin = if backend.configured {
                None
            } else if backend.referenced_by_instances {
                Some(t::instances::used_by_installed())
            } else {
                Some(t::backends::discovered())
            };
            let state = (!matches!(backend.fetch_state, BackendFetchState::Fetched { .. }))
                .then(|| fetch_state_label(&backend.fetch_state));
            let name = title.clone();
            let url = backend.url.clone();
            let sender = sender.clone();
            let failed = matches!(
                backend.fetch_state,
                BackendFetchState::Error(_) | BackendFetchState::Offline
            );
            rows.push(
                h_flex()
                    .px_4()
                    .py_3()
                    .gap_3()
                    .items_center()
                    .child(status_dot(color))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_sm()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .child(title),
                                    )
                                    .children(origin.map(|origin| {
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(origin)
                                    })),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(backend.url.as_str().to_string()),
                            )
                            .children(state.map(|state| {
                                div()
                                    .text_xs()
                                    .text_color(if failed {
                                        color
                                    } else {
                                        cx.theme().muted_foreground
                                    })
                                    .line_clamp(2)
                                    .child(state)
                            })),
                    )
                    .child(
                        Button::new(SharedString::from(format!(
                            "remove-backend-{}",
                            url.as_str()
                        )))
                        .small()
                        .ghost()
                        .icon(IconName::Trash)
                        .tooltip(t::common::remove())
                        .disabled(!backend.configured)
                        .on_click(move |_, window, cx| {
                            let sender = sender.clone();
                            let url = url.clone();
                            confirm_remove(name.clone(), window, cx, move || {
                                sender.send(MessageToBackend::RemoveBackendUrl(url.clone()))
                            });
                        }),
                    ),
            );
        }

        let add = Button::new("add-backend")
            .small()
            .primary()
            .icon(IconName::Plus)
            .label(t::backends::add_backend())
            .disabled(!valid)
            .on_click(cx.listener(|page, _, window, cx| page.add_backend(window, cx)));

        scroll(
            page(t::backends::title(), cx)
                .child(group(t::backends::configured_backends(), cx).map(|this| {
                    if rows.is_empty() {
                        this.child(muted(t::backends::no_backends_yet(), cx))
                    } else {
                        this.child(group_box(cx).children(rows))
                    }
                }))
                .child(
                    group(t::backends::add_backend_section(), cx)
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .child(Input::new(&self.backend_url_input).small()),
                                )
                                .child(add),
                        )
                        .when(show_error, |this| {
                            this.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().danger)
                                    .child(t::backends::manifest_url_hint()),
                            )
                        }),
                ),
        )
    }
}

fn confirm_remove(
    name: impl Into<String>,
    window: &mut Window,
    cx: &mut App,
    on_ok: impl Fn() + 'static,
) {
    let name = name.into();
    let on_ok = std::rc::Rc::new(on_ok);
    window.open_alert_dialog(cx, move |alert, _, _| {
        let on_ok = on_ok.clone();
        alert
            .title(t::common::remove_title(name.clone()))
            .ok_text(t::common::remove())
            .ok_variant(ButtonVariant::Danger)
            .show_cancel(true)
            .cancel_text(t::common::cancel())
            .on_ok(move |_, _, _| {
                on_ok();
                true
            })
    });
}

fn shortcut_row(
    label: &'static str,
    mac: &'static str,
    other: &'static str,
    cx: &App,
) -> gpui_kit::Div {
    let keys = if cfg!(target_os = "macos") {
        mac
    } else {
        other
    };
    setting_row(
        label,
        None,
        gpui_kit::component::kbd::Kbd::new(
            gpui_kit::Keystroke::parse(keys).expect("valid keystroke"),
        ),
        cx,
    )
}
