<p align="center">
  <img src="assets/icon/app.svg" width="128" height="128" alt="Иконка NodeTalk">
</p>

<h1 align="center">NodeTalk</h1>

<p align="center">Мессенджер и передача файлов для локальной сети: без сервера, со сквозным шифрованием.</p>

<p align="center">
  <a href="https://github.com/hightemp/node-talk/actions/workflows/ci.yml"><img src="https://github.com/hightemp/node-talk/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/hightemp/node-talk/actions/workflows/release.yml"><img src="https://github.com/hightemp/node-talk/actions/workflows/release.yml/badge.svg" alt="Release"></a>
  <a href="https://github.com/hightemp/node-talk/releases/latest"><img src="https://img.shields.io/github/v/release/hightemp/node-talk?sort=semver" alt="Latest release"></a>
  <a href="https://github.com/hightemp/node-talk/releases"><img src="https://img.shields.io/github/downloads/hightemp/node-talk/total?label=downloads" alt="Downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow.svg" alt="License: MIT"></a>
  <br>
  <a href="https://tauri.app/"><img src="https://img.shields.io/badge/Rust-Tauri%202-orange?logo=rust" alt="Rust, Tauri 2"></a>
  <a href="https://svelte.dev/"><img src="https://img.shields.io/badge/Svelte-5-ff3e00?logo=svelte&logoColor=white" alt="Svelte 5"></a>
  <a href="#установка"><img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android-lightgrey.svg" alt="Platforms"></a>
</p>

<p align="center"><a href="README.md">English</a> | <b>Русский</b></p>

Мессенджер для локальной сети без сервера: собеседники находят друг
друга сами, переписываются и обмениваются файлами со сквозным
шифрованием — без аккаунтов, серверов и выхода в интернет.

* **Без сервера.** Собеседники находят друг друга через UDP broadcast и
  multicast на всех сетевых интерфейсах; остальных можно добавить по IP.
* **Шифрование** (протокол v2, Noise XX): личность — это ключ, код
  безопасности позволяет её сверить, а собеседник, который внезапно
  вернулся без шифрования, отклоняется.
* **Чат**: отметки о доставке и прочтении, «печатает…», ответы,
  редактирование, удаление, реакции, Markdown с подсветкой кода, поиск,
  очередь для собеседников не в сети.
* **Файлы**: перетаскивание, вставка, докачка с проверкой целостности,
  превью картинок, параллельные передачи.
* **Общие папки** (по желанию, по умолчанию выключены): открыть папки
  или весь компьютер выбранным доверенным пирам с правами для каждого;
  просмотр, скачивание, загрузка и копирование между пирами в
  двухпанельном разделе «Файлы» ([руководство](docs/SHARING.ru.md)).
* **Компьютер и Android**: одно приложение для Windows, macOS, Linux и
  Android 8+, темы (светлая, тёмная, сепия…), свой заголовок окна, трей,
  автозапуск, уведомления с ответом прямо из шторки на Android,
  «Поделиться в NodeTalk».
* **Обновления**: подписанные, по каналам (стабильный/бета), на месте,
  где позволяет пакет, или из офлайн-файла `.ntupdate`.
* **Совместим с 0.1.x**: общается с собеседниками на NodeTalk 0.1.x и
  при первом запуске переносит историю и собеседников из 0.1.x.
* Английский и русский, переключение на лету.

![NodeTalk, светлая тема](screenshots/1.0-chat-light.png)

![NodeTalk, тёмная тема](screenshots/1.0-chat-dark.png)

<img src="screenshots/1.0-mobile.png" alt="NodeTalk на телефоне" width="300">

## Установка

Сборки — на [странице релизов](https://github.com/hightemp/node-talk/releases);
сверяйте их с `SHA256SUMS.txt`.

| Платформа | Файл | Примечания |
| --- | --- | --- |
| Windows 10 1809+ (x64, arm64) | `NodeTalk_<v>_x64-setup.exe` | Ставится для вас или для всех; установка для всех добавляет и правила брандмауэра. `.msi` — для стабильных версий; `_portable.zip` не требует установки (нужен WebView2). |
| macOS 11+ (Apple silicon и Intel) | `NodeTalk_<v>_universal.dmg` | Пока без нотаризации: первый запуск блокируется один раз. macOS 15+: Системные настройки → Конфиденциальность и безопасность → «Всё равно открыть»; раньше: правый клик по NodeTalk → «Открыть». |
| Linux (x86_64, aarch64) | `.AppImage`, `.deb`, `.rpm` | AppImage обновляется сам; deb/rpm — через менеджер пакетов. Нужен WebKitGTK 4.1 (Ubuntu 22.04+, Debian 12+, Fedora 38+). |
| Android 8+ | `NodeTalk_<v>_universal.apk` | Разрешите установку из браузера или файлового менеджера. Обновления ставятся из самого приложения. |

Все устройства должны быть в одной сети (или доступны по IP). На Windows
разрешите NodeTalk в частных сетях, если система спросит.

### Переход с NodeTalk 0.1.x

Установите 1.0 рядом с 0.1.x. При первом запуске NodeTalk 1.0 найдёт
базу 0.1.x и предложит перенести личность, собеседников и историю (это
можно сделать и позже: «Настройки → Данные → Импорт из NodeTalk 0.1.x»).
После этого не запускайте 0.1.x на этом устройстве: два приложения с
одной личностью сбивают собеседников с толку. 1.0 продолжает общаться с
теми, кто остался на 0.1.x, без шифрования, пока вы не выключите
совместимость.

## Разработка

Нужны Rust (см. `rust-toolchain.toml`), Node 24 (`.nvmrc`, подхватывается
через nvm, если он установлен) и pnpm (`corepack enable pnpm`). Основные
команды собраны в `Makefile`; `make` выводит их список:

```bash
make install      # JS-зависимости
make dev          # десктопное приложение
make dev-ui       # только интерфейс в браузере, на демо-данных
make dev-sandbox  # приложение с временной папкой данных, без LAN и импорта 0.1.x (Linux)
make check        # lint и все тесты, как в CI
```

Для Android (от 8.0, API 26) нужны ещё Android SDK, NDK (`NDK_HOME`),
JDK 17 и Rust-таргеты Android
(`rustup target add aarch64-linux-android armv7-linux-androideabi
i686-linux-android x86_64-linux-android`):

```bash
make android-dev  # запуск на подключённом устройстве или эмуляторе
make android-apk  # debug APK для каждого ABI
make android-unit  # unit-тесты Kotlin (после android-apk)
make android-smoke  # установка на ANDROID_SERIAL, переписка с CLI-узлом на хосте
```

## Документация

| Документ | Тема |
| --- | --- |
| [PRD.ru.md](PRD.ru.md) · [TASKS.ru.md](TASKS.ru.md) | Требования и план 1.0 |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Целевая архитектура 1.0 |
| [docs/SHARING.ru.md](docs/SHARING.ru.md) | Общие папки: как пользоваться и что они открывают |
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | Сетевой протокол |
| [docs/BUILD.md](docs/BUILD.md) | Сборка на каждой ОС |
| [docs/PACKAGING.ru.md](docs/PACKAGING.ru.md) | Установщики и пакеты |
| [docs/RELEASE.ru.md](docs/RELEASE.ru.md) | Релизы, ключи подписи, манифесты обновлений |
| [CHANGELOG.md](CHANGELOG.md) | Изменения по версиям |
| [docs/TESTING.md](docs/TESTING.md) | Стратегия тестирования |

## Релизы

Тег `v1.2.3` (или `v1.2.3-beta.1`) собирает все пакеты, подписывает
артефакты обновлятора и APK и публикует их вместе с `SHA256SUMS.txt`,
манифестами обновлений и офлайн-пакетами
([docs/RELEASE.ru.md](docs/RELEASE.ru.md)). Исходники Qt 0.1.x удалены
после 1.0.0 и остались в истории git (тег `v1.0.0`, `legacy/qt`).

## Лицензия

[MIT](LICENSE)
