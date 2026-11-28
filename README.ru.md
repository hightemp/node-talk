# NodeTalk

[![CI](https://github.com/hightemp/node-talk/actions/workflows/ci.yml/badge.svg)](https://github.com/hightemp/node-talk/actions/workflows/ci.yml)
[![Release](https://github.com/hightemp/node-talk/actions/workflows/release.yml/badge.svg)](https://github.com/hightemp/node-talk/actions/workflows/release.yml)
[![Latest release](https://img.shields.io/github/v/release/hightemp/node-talk?sort=semver)](https://github.com/hightemp/node-talk/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/hightemp/node-talk/total?label=downloads)](https://github.com/hightemp/node-talk/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

[English](README.md) | **Русский**

Бессерверный кроссплатформенный P2P-мессенджер для локальной сети.

> **NodeTalk 1.0 переписывается** на Rust + Tauri 2 + Svelte 5 с
> поддержкой Android, темами, кастомным заголовком окна, шифрованным
> протоколом v2 и обратной совместимостью с 0.1.x. Подробности —
> [PRD.ru.md](PRD.ru.md), [TASKS.ru.md](TASKS.ru.md),
> [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). Ниже описан текущий
> Qt-релиз (0.1.x).

* Без центрального сервера. Пиры находят друг друга через UDP broadcast
  и multicast в локальной подсети (рассылка по всем активным
  неloopback IPv4-интерфейсам — работает, даже когда маршрут по
  умолчанию занят VPN).
* Прямой TCP-транспорт в LAN — никогда не идёт через `HTTP_PROXY` /
  `HTTPS_PROXY`, даже если они заданы.
* Личные чаты с отметками доставки и прочтения и индикатором набора.
* Передача файлов с докачкой и проверкой SHA-256.
* Постоянная идентичность пира (UUID + отпечаток), не зависящая от IP.
* Явное подтверждение доверия, блокировка пиров, ручное добавление по IP.
* История, настройки, передачи и журнал событий в SQLite.
* Интеграция с системным треем, уведомления, защита от повторного
  запуска.
* Интерфейс на английском и русском с **переключением языка на лету**.
* Однооконный интерфейс на Qt Widgets, пузыри сообщений читаются и в
  светлой, и в тёмной теме системы.

![](screenshots/2026-04-18_21-36.png)

![](screenshots/2026-04-18_21-37.png)

## Быстрый старт

```bash
git clone https://github.com/hightemp/node-talk.git
cd node-talk/legacy/qt
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --parallel
./build/NodeTalk
```

Нужны **Qt 6.4+** и компилятор C++17. Подробные инструкции для каждой
ОС — в [docs/BUILD.md](docs/BUILD.md) (на английском).

### Разработка 1.0 (Tauri, в работе)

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
| [docs/PROTOCOL.md](docs/PROTOCOL.md) | Сетевой протокол |
| [docs/BUILD.md](docs/BUILD.md) | Сборка на каждой ОС |
| [docs/PACKAGING.md](docs/PACKAGING.md) | Сборка установщиков |
| [docs/RELEASE.md](docs/RELEASE.md) | Теги и публикация релизов |
| [docs/TESTING.md](docs/TESTING.md) | Стратегия тестирования |

## Релизы

Готовые сборки — на
[странице релизов](https://github.com/hightemp/node-talk/releases):
Linux (`.AppImage`, `.tar.gz`, `.deb`), Windows (portable `.zip` и
установщик), macOS (`.app` в zip и `.dmg`). К каждому релизу
прикладываются `RELEASE-MANIFEST.md` и `SHA256SUMS.txt`.

## Лицензия

[MIT](LICENSE)
