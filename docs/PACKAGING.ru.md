# Сборка пакетов NodeTalk

Как собираются установщики и пакеты NodeTalk 1.0 (PRD §10, T-1201,
T-1204). В релизе всё это делает CI по тегу ([RELEASE.ru.md](RELEASE.ru.md));
команды ниже повторяют это локально.

## Артефакты

| ОС | Артефакт | Обновление |
| --- | --- | --- |
| Windows x64, arm64 | `NodeTalk_<v>_<arch>-setup.exe` (NSIS, для пользователя или для всех) | на месте |
| Windows x64, arm64 | `NodeTalk_<v>_<arch>_en-US.msi` (только стабильные версии: WiX не принимает `-alpha`) | на месте |
| Windows x64, arm64 | `NodeTalk_<v>_<arch>_portable.zip` (нужен WebView2) | ссылка на скачивание |
| macOS 11+ | `NodeTalk_<v>_universal.dmg`, `NodeTalk_<v>_universal.app.tar.gz` (для обновлятора) | на месте |
| Linux x86_64, aarch64 | `NodeTalk_<v>_<arch>.AppImage` | на месте |
| Linux x86_64, aarch64 | `NodeTalk_<v>_<arch>.deb`, `NodeTalk_<v>_<arch>.rpm` | менеджер пакетов |
| Android 8+ | `NodeTalk_<v>_universal.apk`, `NodeTalk_<v>_<abi>.apk`, `NodeTalk_<v>.aab` | установщик в приложении |
| все | `NodeTalk_<v>_<kind>.ntupdate` (офлайн-обновление), `SHA256SUMS.txt` | — |

У артефактов обновлятора есть файл `.sig` (minisign, ключ релизов).

## Desktop

Настройки пакетов — в `src-tauri/tauri.conf.json` (`bundle`):

- **Windows**: NSIS с выбором языка (английский, русский) и хуками
  брандмауэра в `src-tauri/windows/hooks.nsh` (UDP 45821–45822 и сама
  программа, только частные и доменные сети; добавляются при установке
  для всех пользователей, удаляются при удалении); MSI через WiX;
  загрузчик WebView2 по необходимости. В portable-zip лежат
  `nodetalk.exe` и маркер `NodeTalk.portable`, поэтому приложение
  предлагает ссылку на скачивание, а не обновление на месте.
- **macOS**: `.app` и DMG, от macOS 11. Сборки не подписаны и не
  нотаризованы сертификатом Apple, поэтому скачанную копию Gatekeeper
  один раз блокирует («Apple не удалось подтвердить…», «Готово» /
  «Переместить в Корзину»). macOS 15+: Системные настройки →
  Конфиденциальность и безопасность → «Всё равно открыть». macOS 14 и
  раньше: правый клик → «Открыть». Обновления, установленные
  приложением, повторно не блокируются.
- **Linux**: AppImage, deb (`libwebkit2gtk-4.1-0`, `libgtk-3-0`) и rpm
  (`webkit2gtk4.1`, `gtk3`). Для трея нужен `libayatana-appindicator3`.
  Приложение запускается с `WEBKIT_DISABLE_DMABUF_RENDERER=1`, если эта
  переменная не задана (иначе WebKitGTK падает на NVIDIA, T-1401);
  значение `0` оставляет DMA-BUF-рендерер.
- **Камера** (фото во вложениях, T-1402): macOS при первом обращении
  показывает `NSCameraUsageDescription` из `src-tauri/Info.plist`; на
  Android объявлено разрешение `CAMERA` (запрашивается при первом
  использовании) и необязательная `android.hardware.camera`; на Windows
  действует «Параметры → Конфиденциальность → Камера».

```bash
# Зависимости сборки на Linux (Ubuntu 22.04+)
sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf rpm
pnpm tauri build --bundles appimage,deb,rpm
# Windows: pnpm tauri build --bundles nsis,msi
# macOS:   rustup target add aarch64-apple-darwin x86_64-apple-darwin
#          pnpm tauri build --bundles app,dmg --target universal-apple-darwin
```

Подписи обновлятора требуют ключ релизов в `TAURI_SIGNING_PRIVATE_KEY`
(и `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) и
`--config '{"bundle":{"createUpdaterArtifacts":true}}'`. Локальные
сборки без ключа дают неподписанные пакеты — для проверки этого хватает.

## Android

```bash
pnpm tauri android build --apk --aab           # universal APK + AAB
pnpm tauri android build --apk --split-per-abi # APK для каждого ABI
```

Release-сборки подписываются, если задан keystore: через переменные
окружения (CI) или неотслеживаемый
`src-tauri/gen/android/app/keystore.properties`:

| Переменная | `keystore.properties` |
| --- | --- |
| `NODETALK_KEYSTORE_FILE` | `storeFile` |
| `NODETALK_KEYSTORE_PASSWORD` | `storePassword` |
| `NODETALK_KEY_ALIAS` | `keyAlias` |
| `NODETALK_KEY_PASSWORD` | `keyPassword` |

Без него release APK не подписан. Установленные приложения обновляются
только APK с тем же сертификатом: храните резервную копию keystore.

`versionCode` выводится из версии (`scripts/set-version.mjs`):
`((major·100 + minor)·100 + patch)·100 + стадия`, где `-alpha.N` = N,
`-beta.N` = 30 + N, `-rc.N` = 60 + N, релиз = 99, поэтому каждая
предварительная версия ставится поверх предыдущей.

## Офлайн-пакеты обновлений

`scripts/update-manifest.mjs` рядом с манифестами обновлений создаёт по
папке на тип устройства (`linux-x86_64`, `linux-aarch64`,
`macos-universal`, `windows-x86_64`, `windows-aarch64`, `android`); CI
упаковывает каждую в `NodeTalk_<v>_<kind>.ntupdate`: `manifest.json`
(манифест, где URL — имена файлов в архиве) и подписанные артефакты.
«Установить обновление из файла…» проверяет их так же, как загрузку.
