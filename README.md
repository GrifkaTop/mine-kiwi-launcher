# Mine Kiwi Launcher

Лаунчер для сервера **Mine Kiwi** на Windows 10 и 11 (x64). Он автоматически скачивает клиентскую сборку **Society: Sunlit Valley 4.2.2**, устанавливает Minecraft 1.20.1, Forge 47.4.0 и Java 17 и добавляет сервер в список сетевой игры.

[Скачать для Windows](https://github.com/GrifkaTop/mine-kiwi-launcher/releases/latest/download/Mine-Kiwi-Launcher.exe) · [Релизы и контрольные суммы](https://github.com/GrifkaTop/mine-kiwi-launcher/releases)

## Первый запуск

1. Запустите **Mine-Kiwi-Launcher.exe**, нажмите **Скачать** и выберите папку для сборки. Лаунчер покажет подготовку Java, Forge и игровых файлов, затем загрузит моды, ресурспаки, шейдеры и настройки. Для самой сборки потребуется скачать около 686 МиБ. Игровые файлы и Java загружаются отдельно.
2. Нажмите **Войти** и во вкладке **Аккаунт** выберите **Авторизоваться на Ely.by**. Завершите вход в браузере и вернитесь в лаунчер. В той же вкладке можно войти по нику.
3. Нажмите **Запустить**, а в Minecraft откройте **Сетевая игра → Mine Kiwi**.

Кнопка синхронизации восстанавливает недостающие и повреждённые файлы сборки. По умолчанию она сохраняет локальные настройки. Папку сборки можно изменить через кнопку с папкой, а путь к Java и объём памяти — через шестерёнку.

Файлы загружаются из [оригинального клиентского релиза](https://www.curseforge.com/minecraft/modpacks/society-sunlit-valley/files/9792131) и проверяются по списку версий и контрольных сумм [из репозитория автора сборки](https://github.com/Chakyl/society-sunlit-valley/blob/master/pakku-lock.json). Для установки достаточно интернета и лаунчера.

Пароль и код двухфакторной защиты вводятся на сайте Ely.by. После входа лаунчер получает и сохраняет локальную сессию через [OAuth 2.0 Ely.by](https://docs.ely.by/ru/oauth.html). Игровой сервер работает в offline-режиме и принимает игроков по нику.

## Исходники

Проект основан на [Potato Launcher](https://github.com/Petr1Furious/potato-launcher), продолжении [DVA SMP Launcher Ванюты](https://github.com/vanutp/dva_smp_launcher). Лицензия исходного кода — [MIT](LICENSE). Моды и Minecraft в релиз не входят.

Релизы Windows собираются в [GitHub Actions](https://github.com/GrifkaTop/mine-kiwi-launcher/actions/workflows/windows-release.yml). Для локальной сборки нужны Rust из `rust-toolchain.toml`, Visual Studio Build Tools с C++ и Windows SDK. Запуск сборки из папки проекта:

```powershell
cargo build --locked --release --bin launcher
```
