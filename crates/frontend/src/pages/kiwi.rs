use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Sizable, WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    h_flex,
    input::{Input, InputState},
    scroll::ScrollableElement,
    v_flex,
};
use gpui_kit::{
    App, Context, ImageSource, IntoElement, ObjectFit, RenderImage, Window, div, img, prelude::*,
    rgb, rgba,
};
use launcher_bridge::{InstanceLiveStatus, InstanceView, MessageToBackend, SOCIETY_PROFILE_LABEL};
use smallvec::SmallVec;

use super::{
    common::open_path,
    instances::{InstancesPage, Route},
};
use crate::{
    component::progress::task_progress_rows,
    ui::{dialog_width, ui_len},
};

fn valley_image() -> Option<Arc<RenderImage>> {
    static IMAGE: OnceLock<Option<Arc<RenderImage>>> = OnceLock::new();
    IMAGE
        .get_or_init(|| {
            let mut pixels =
                image::load_from_memory(include_bytes!("../../../../packaging/kiwi-valley.png"))
                    .ok()?
                    .to_rgba8();
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            Some(Arc::new(RenderImage::new(SmallVec::from_elem(
                image::Frame::new(pixels),
                1,
            ))))
        })
        .clone()
}

fn society(instances: &[InstanceView]) -> Option<&InstanceView> {
    instances
        .iter()
        .find(|instance| instance.display_name.as_ref() == SOCIETY_PROFILE_LABEL)
        .or_else(|| {
            instances
                .iter()
                .find(|instance| instance.dir_name.starts_with("society-sunlit-valley-4-2-2"))
        })
}

impl InstancesPage {
    pub(super) fn render_kiwi_home(
        &self,
        instances: &[InstanceView],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let instance = society(instances);
        let handle = instance.map(|i| i.handle.clone());
        let active = self
            .data
            .accounts
            .read(cx)
            .accounts
            .iter()
            .find(|account| account.selected);
        let account_key = active.map(|account| account.key.clone());
        let mask_nick = self.data.settings.read(cx).settings.hide_usernames_in_cards;
        let account_name = active.map_or_else(
            || "Вход не выполнен".into(),
            |account| {
                if mask_nick {
                    "Вход выполнен".into()
                } else {
                    account.data.user_info.username.clone()
                }
            },
        );
        let (status, action, icon) = match instance.map(|instance| &instance.status) {
            Some(InstanceLiveStatus::Installing { .. })
                if instance.is_some_and(|instance| instance.locally_installed) =>
            {
                ("Синхронизация сборки", "Отменить", IconName::X)
            }
            Some(InstanceLiveStatus::Installing { .. }) => {
                ("Установка сборки", "Отменить", IconName::X)
            }
            Some(InstanceLiveStatus::LaunchPreparing { .. }) => {
                ("Подготовка игры", "Отменить", IconName::X)
            }
            Some(InstanceLiveStatus::Running) => {
                ("Minecraft запущен", "Остановить", IconName::Square)
            }
            Some(InstanceLiveStatus::InstallFailed(_)) => {
                ("Установка прервана", "Повторить", IconName::RotateCcw)
            }
            _ if instance.is_some_and(|instance| instance.locally_installed) => {
                ("Сборка готова к запуску", "Запустить", IconName::Play)
            }
            _ => ("Сборка ещё не скачана", "Скачать", IconName::Download),
        };
        let action_instance = instance.cloned();
        let action_key = account_key.clone();
        let sync_handle = instance
            .filter(|instance| instance.locally_installed)
            .map(|instance| instance.handle.clone());
        let busy = instance.is_some_and(|instance| super::common::instance_busy(&instance.status));
        let folder_instance = instance.cloned();
        let settings_handle = instance
            .filter(|instance| instance.locally_installed)
            .map(|instance| instance.handle.clone());
        let tasks = instance.and_then(|instance| instance.status.active_tasks());
        let after_install = instance
            .filter(|instance| matches!(instance.status, InstanceLiveStatus::Installing { .. }))
            .and_then(|instance| instance.launch_after_install)
            .zip(handle);
        let progress_rows = tasks.map_or(0, |tasks| {
            tasks.iter().filter(|task| !task.finished).count()
        });
        let progress_height =
            44.0 * progress_rows as f32 + if after_install.is_some() { 30.0 } else { 0.0 };
        let hero_height = (window.viewport_size().height
            - ui_len(274.0 + progress_height).to_pixels(window.rem_size()))
        .max(ui_len(106.0).to_pixels(window.rem_size()));

        v_flex()
            .size_full()
            .overflow_y_scrollbar()
            .bg(rgb(0x132225))
            .child(
                v_flex()
                    .w_full()
                    .items_center()
                    .overflow_hidden()
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(hero_height)
                            .overflow_hidden()
                            .children(valley_image().map(|hero| {
                                img(ImageSource::Render(hero))
                                    .absolute()
                                    .inset_0()
                                    .size_full()
                                    .object_fit(ObjectFit::Cover)
                            }))
                            .child(div().absolute().inset_0().bg(rgba(0x101b2066)))
                            .child(
                                v_flex()
                                    .absolute()
                                    .bottom_0()
                                    .left_0()
                                    .px_5()
                                    .pb_4()
                                    .text_color(rgb(0xf5f7ea))
                                    .child(div().text_xs().child("SOCIETY"))
                                    .child(
                                        div()
                                            .text_size(ui_len(37.0))
                                            .font_family("Georgia")
                                            .child("Sunlit Valley"),
                                    ),
                            ),
                    )
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(ui_len(660.0))
                            .px_5()
                            .pt_3()
                            .pb_5()
                            .gap_3()
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_3()
                                    .items_center()
                                    .px_3()
                                    .py_2()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgb(0x344d4d))
                                    .bg(rgb(0x182b30))
                                    .child(super::common::avatar(&account_name))
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(rgb(0xa6bcb5))
                                                    .child("Аккаунт"),
                                            )
                                            .child(div().text_sm().truncate().child(account_name)),
                                    )
                                    .child(
                                        Button::new("kiwi-account")
                                            .small()
                                            .outline()
                                            .label(if account_key.is_some() {
                                                "Аккаунт"
                                            } else {
                                                "Войти"
                                            })
                                            .on_click(cx.listener(|page, _, window, cx| {
                                                page.navigate(Route::Accounts, window, cx)
                                            })),
                                    ),
                            )
                            .child(div().text_sm().text_color(rgb(0xb9cec5)).child(status))
                            .when_some(tasks, |this, tasks| {
                                this.child(task_progress_rows(tasks, cx))
                            })
                            .when_some(after_install, |this, (checked, instance)| {
                                let sender = self.data.backend_sender.clone();
                                this.child(
                                    Checkbox::new("kiwi-auto-launch")
                                        .checked(checked)
                                        .small()
                                        .label("Запустить после установки")
                                        .disabled(account_key.is_none())
                                        .on_click(move |value, _, _| {
                                            sender.send(MessageToBackend::SetLaunchAfterInstall {
                                                instance: instance.clone(),
                                                enabled: *value,
                                            })
                                        }),
                                )
                            })
                            .child(
                                Button::new("kiwi-primary")
                                    .w_full()
                                    .h(ui_len(46.0))
                                    .primary()
                                    .icon(icon)
                                    .label(action)
                                    .on_click(cx.listener(move |page, _, window, cx| {
                                        let sender = &page.data.backend_sender;
                                        match action_instance.as_ref() {
                                            Some(i)
                                                if matches!(
                                                    i.status,
                                                    InstanceLiveStatus::Installing { .. }
                                                ) =>
                                            {
                                                sender.send(MessageToBackend::CancelInstall(
                                                    i.handle.clone(),
                                                ))
                                            }
                                            Some(i)
                                                if matches!(
                                                    i.status,
                                                    InstanceLiveStatus::Running
                                                        | InstanceLiveStatus::LaunchPreparing { .. }
                                                ) =>
                                            {
                                                sender.send(MessageToBackend::KillInstance(
                                                    i.handle.clone(),
                                                ))
                                            }
                                            Some(i)
                                                if matches!(
                                                    i.status,
                                                    InstanceLiveStatus::InstallFailed(_)
                                                ) && !i.locally_installed =>
                                            {
                                                sender.send(MessageToBackend::RetryCreateLocal(
                                                    i.handle.clone(),
                                                ))
                                            }
                                            Some(i) if i.locally_installed => {
                                                if let Some(account) = action_key.clone() {
                                                    sender.send(MessageToBackend::Launch {
                                                        instance: i.handle.clone(),
                                                        account: Some(account),
                                                    });
                                                } else {
                                                    page.navigate(Route::Accounts, window, cx);
                                                }
                                            }
                                            _ => page.open_kiwi_location(true, window, cx),
                                        }
                                    })),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap_1()
                                    .child(
                                        Button::new("kiwi-info")
                                            .accessibility_label("О сборке")
                                            .flex_1()
                                            .outline()
                                            .icon(IconName::Info)
                                            .tooltip("О сборке")
                                            .on_click(|_, window, cx| {
                                                window.open_dialog(cx, |dialog, _, _| {
                                                    dialog.title(SOCIETY_PROFILE_LABEL).child(
                                                        "Minecraft 1.20.1 · Forge 47.4.0 · Java 17",
                                                    )
                                                })
                                            }),
                                    )
                                    .child(
                                        Button::new("kiwi-folder")
                                            .accessibility_label("Папка сборки")
                                            .flex_1()
                                            .outline()
                                            .icon(IconName::FolderOpen)
                                            .tooltip("Папка сборки")
                                            .on_click(cx.listener(move |page, _, window, cx| {
                                                page.show_kiwi_folder(
                                                    folder_instance.as_ref(),
                                                    busy,
                                                    window,
                                                    cx,
                                                )
                                            })),
                                    )
                                    .child(
                                        Button::new("kiwi-sync")
                                            .accessibility_label("Синхронизировать сборку")
                                            .flex_1()
                                            .outline()
                                            .icon(IconName::RotateCcw)
                                            .tooltip("Синхронизировать сборку")
                                            .disabled(busy || sync_handle.is_none())
                                            .on_click(cx.listener(move |page, _, window, cx| {
                                                if let Some(handle) = sync_handle.clone() {
                                                    page.open_kiwi_sync(handle, window, cx);
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("kiwi-settings")
                                            .accessibility_label("Настройки")
                                            .flex_1()
                                            .outline()
                                            .icon(IconName::Settings)
                                            .tooltip("Настройки")
                                            .on_click(cx.listener(move |page, _, window, cx| {
                                                let route = settings_handle
                                                    .clone()
                                                    .map_or(Route::Settings, Route::GameSettings);
                                                page.navigate(route, window, cx);
                                            })),
                                    ),
                            ),
                    ),
            )
    }

    fn show_kiwi_folder(
        &self,
        instance: Option<&InstanceView>,
        busy: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.data.launcher_dir.clone();
        let game = instance
            .filter(|instance| instance.locally_installed)
            .map(|instance| crate::game_dir(&root, &instance.dir_name));
        let page = cx.entity().downgrade();
        let notifications = self.data.notifications.clone();
        window.open_dialog(cx, move |dialog, window, _| {
            let shown = game.clone().unwrap_or_else(|| root.clone());
            let open = shown.clone();
            let notifications = notifications.clone();
            let page = page.clone();
            dialog
                .w(dialog_width(window, 365.0))
                .title("Папка сборки")
                .child(
                    v_flex()
                        .gap_3()
                        .child(div().text_sm().child(shown.display().to_string()))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    Button::new("kiwi-show-folder")
                                        .outline()
                                        .icon(IconName::FolderOpen)
                                        .label("Открыть")
                                        .disabled(!shown.is_dir())
                                        .on_click(move |_, _, cx| {
                                            if let Err(error) = open_path(&open) {
                                                notifications.update(cx, |entries, cx| {
                                                    entries.push(
                                                        launcher_bridge::NotificationLevel::Error,
                                                        error.to_string(),
                                                        cx,
                                                    )
                                                });
                                            }
                                        }),
                                )
                                .child(
                                    Button::new("kiwi-edit-folder")
                                        .primary()
                                        .label("Изменить")
                                        .disabled(busy)
                                        .on_click(move |_, window, cx| {
                                            window.close_dialog(cx);
                                            let _ = page.update(cx, |page, cx| {
                                                page.open_kiwi_location(false, window, cx)
                                            });
                                        }),
                                ),
                        ),
                )
        });
    }

    fn open_kiwi_location(&self, install: bool, window: &mut Window, cx: &mut Context<Self>) {
        let location = self.data.launcher_dir.to_string_lossy().into_owned();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(location));
        let sender = self.data.backend_sender.clone();
        let notifications = self.data.notifications.clone();
        window.open_dialog(cx, move |dialog, window, _| {
            let input = input.clone();
            let sender = sender.clone();
            let choose_sender = sender.clone();
            let notifications = notifications.clone();
            dialog
                .w(dialog_width(window, 375.0))
                .title(if install {
                    "Куда скачать сборку?"
                } else {
                    "Изменить папку сборки"
                })
                .child(
                    v_flex()
                        .gap_3()
                        .child(div().text_sm().child(if install {
                            "Сюда будут установлены моды, Minecraft, Forge и Java."
                        } else {
                            "Если сборки в этой папке ещё нет, лаунчер предложит скачать её."
                        }))
                        .child(Input::new(&input))
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    Button::new("kiwi-browse-folder")
                                        .outline()
                                        .icon(IconName::FolderOpen)
                                        .label("Выбрать папку")
                                        .on_click(move |_, window, cx| {
                                            let selection =
                                                cx.prompt_for_paths(gpui_kit::PathPromptOptions {
                                                    files: false,
                                                    directories: true,
                                                    multiple: false,
                                                    prompt: None,
                                                });
                                            let sender = choose_sender.clone();
                                            window.close_dialog(cx);
                                            cx.spawn(async move |_| {
                                                if let Ok(Ok(Some(paths))) = selection.await
                                                    && let Some(path) = paths.into_iter().next()
                                                {
                                                    sender.send(
                                                        MessageToBackend::SetMineKiwiFolder {
                                                            path,
                                                            install,
                                                        },
                                                    );
                                                }
                                            })
                                            .detach();
                                        }),
                                )
                                .child(
                                    Button::new("kiwi-confirm-location")
                                        .primary()
                                        .label(if install {
                                            "Скачать"
                                        } else {
                                            "Сохранить"
                                        })
                                        .on_click(move |_, window, cx| {
                                            let path = PathBuf::from(input.read(cx).value().trim());
                                            if !path.is_absolute() {
                                                notifications.update(cx, |entries, cx| {
                                                    entries.push(
                                                        launcher_bridge::NotificationLevel::Warning,
                                                        "Укажите полный путь к папке сборки.",
                                                        cx,
                                                    )
                                                });
                                                return;
                                            }
                                            sender.send(MessageToBackend::SetMineKiwiFolder {
                                                path,
                                                install,
                                            });
                                            window.close_dialog(cx);
                                        }),
                                ),
                        ),
                )
        });
    }

    fn open_kiwi_sync(
        &self,
        handle: instance::storage::InstanceHandle,
        window: &mut Window,
        cx: &mut App,
    ) {
        let sender = self.data.backend_sender.clone();
        let reset = std::rc::Rc::new(std::cell::Cell::new(false));
        window.open_dialog(cx, move |dialog, window, _| {
            let sender = sender.clone();
            let handle = handle.clone();
            let reset_input = reset.clone();
            let reset_value = reset.clone();
            dialog.w(dialog_width(window, 375.0)).title("Синхронизация сборки").child(
                v_flex()
                    .gap_3()
                    .child(div().text_sm().child(
                        "Проверит файлы сборки и заново скачает отсутствующие или повреждённые.",
                    ))
                    .child(
                        Checkbox::new("kiwi-reset-configs")
                            .label("Сбросить конфиги сборки")
                            .on_click(move |value, _, _| reset_input.set(*value)),
                    )
                    .child(
                        Button::new("kiwi-start-sync")
                            .primary()
                            .label("Синхронизировать")
                            .on_click(move |_, window, _cx| {
                                sender.send(MessageToBackend::InstallInstance {
                                    handle: handle.clone(),
                                    force_overwrite: reset_value.get(),
                                    launch_after_install: None,
                                });
                                window.close_dialog(_cx);
                            }),
                    ),
            )
        });
    }
}
