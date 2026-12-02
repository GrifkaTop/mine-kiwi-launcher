# Mine Kiwi Launcher

Лаунчер для сервера **Mine Kiwi** на Windows 10 и 11 (x64). Он импортирует клиентскую сборку **Society: Sunlit Valley 4.2.2**, устанавливает Minecraft 1.20.1, Forge 47.4.0 и Java 17 и добавляет сервер в список сетевой игры.

[Скачать для Windows](https://github.com/GrifkaTop/mine-kiwi-launcher/releases/latest/download/Mine-Kiwi-Launcher.exe) · [Релизы и контрольные суммы](https://github.com/GrifkaTop/mine-kiwi-launcher/releases)

## Первый запуск

1. Установите [Society: Sunlit Valley 4.2.2 в CurseForge](https://www.curseforge.com/minecraft/modpacks/society-sunlit-valley/files/9792131). В профиле сборки откройте меню и нажмите **Open Folder**.
2. Запустите **Mine-Kiwi-Launcher.exe**, нажмите **Импорт Society 4.2.2** и укажите открытую папку профиля. Лаунчер скопирует моды и настройки в отдельный профиль. Исходной копией CurseForge можно продолжать пользоваться отдельно.
3. Откройте **Аккаунты**. Укажите ник для локального входа или нажмите **Войти через Ely.by**. Если на аккаунте включена двухфакторная защита, введите одноразовый код.
4. Выберите аккаунт на карточке сборки, нажмите запуск, а в Minecraft откройте **Сетевая игра → Mine Kiwi**.

Ely.by проверяет данные аккаунта через [свой игровой API](https://docs.ely.by/ru/minecraft-auth.html). Пароль и одноразовый код используются только для запроса входа, лаунчер сохраняет локальную сессию. Игровой сервер работает в offline-режиме и принимает игроков по нику.

## Исходники

Проект основан на [Potato Launcher](https://github.com/Petr1Furious/potato-launcher), продолжении [DVA SMP Launcher Ванюты](https://github.com/vanutp/dva_smp_launcher). Лицензия исходного кода — [MIT](LICENSE). Моды и Minecraft в релиз не входят.

Релизы Windows собираются в [GitHub Actions](https://github.com/GrifkaTop/mine-kiwi-launcher/actions/workflows/windows-release.yml). Для локальной сборки нужны Rust из `rust-toolchain.toml`, Visual Studio Build Tools с C++ и Windows SDK. Запуск сборки из папки проекта:

```powershell
cargo build --locked --release --bin launcher
```
