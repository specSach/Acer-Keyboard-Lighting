# Разработка и выпуск версий

`main` хранит текущие исходники. Тег `vX.Y.Z` указывает на конкретный выпуск. История Git начинается с `v0.8.2`. Готовые пакеты и их контрольные суммы хранятся в GitHub Releases.

## Структура

| Путь | Назначение |
| --- | --- |
| `core/src/` | Профили, выбор цвета, правила питания, переходы и работа с файлами |
| `core/src/bin/` | `acer-kbd-sync` для синхронизации и `acer-kbd-hw` для привилегированных операций ACPI |
| `cli/` | Консольная команда `acer-kbd`, общие операции и точка входа службы `acer-kbd-watch` |
| `src/` | Интерфейс `acer-kbd-gui`, контроллер Rust, компоненты Qt Quick, интеграция с Wayland и D-Bus |
| `src/i18n/` | Русский и английский каталоги интерфейса |
| `bin/`, `tests/` | Сборка, установка, проверки и измерения производительности |
| `pkgbuild/` | Рецепт Arch Linux, службы systemd, политика polkit и файлы запуска |

## Подготовка

1. Вносите изменения отдельными коммитами. Для исправлений увеличивайте третью часть версии, для новых функций — вторую.
2. Обновите версию в `[workspace.package]` в `Cargo.toml`, `src/main.cpp` и `pkgbuild/PKGBUILD` (`pkgver`, для новой версии `pkgrel=1`). Обновите `Cargo.lock` через `cargo check --workspace` с `QMAKE=/usr/bin/qmake6`.
3. Обновите оба README и добавьте запись в `CHANGELOG.md`. Проверьте примеры команд и имена пакетов.
4. Выполните проверки из корня проекта в сеансе Omarchy:

```sh
cargo fmt --all --check
bin/build
bin/test
QMAKE=/usr/bin/qmake6 cargo clippy --workspace --all-targets --release --locked -- -D warnings
git diff --check
```

После изменений автоматизации проверьте на устройстве ручное выключение, гашение экрана и восстановление после сна. Для проверки интерфейса используйте `ACER_KBD_STRESS=full bin/test --offline`. Для RC используйте `--prerelease --latest=false`, тег вида `v1.0.0-rc.1` и версию Arch `1.0.0rc1`. До стабильного релиза замерьте `acer-kbd performance` со статическим цветом и при каждом режиме плавности, проверьте работу от батареи и обновление с предыдущей версии.

На рабочем столе Omarchy сравните результаты `python3 tests/wallpapers.py /usr/bin/acer-kbd target/release/acer-kbd` и `dbus-run-session -- python3 tests/events_bench.py target/release/acer-kbd 100`. Эти проверки используют временные профили. После разделения исполняемых файлов проверяйте `open`, `quick` и `power watch` также из распакованного пакета: команда ищет компоненты рядом с собой в `target/release` или в `usr/lib/acer-kbd` относительно `usr/bin`.

## Сборка и публикация

После коммита соберите **только содержимое коммита** в отдельной папке. Пример для следующего исправления, версию замените на фактическую:

```sh
set -e
version=1.0.0
out=$(mktemp -d /var/tmp/acer-kbd-release.XXXXXXXX)
git archive HEAD | tar -x -C "$out"
(
  cd "$out/pkgbuild"
  makepkg
  sha256sum acer-kbd-*.pkg.tar.zst > SHA256SUMS
  sha256sum -c SHA256SUMS
  pacman -Qip acer-kbd-*.pkg.tar.zst
)
```

Проверьте версию, содержимое пакета (`pacman -Qlp`) и отсутствие личных путей в метаданных и бинарниках. Затем из корня репозитория в том же терминале:

```sh
git tag -a "v$version" -m "Acer Keyboard Lighting $version"
git push --atomic origin main "v$version"
gh release create "v$version" --verify-tag --draft \
  --title "Acer Keyboard Lighting v$version" \
  "$out"/pkgbuild/acer-kbd-*.pkg.tar.zst "$out/pkgbuild/SHA256SUMS"
```

В черновике опишите изменения, совместимость и порядок обновления. Опубликуйте релиз и проверьте контрольную сумму скачанного пакета. Для последующих исправлений создавайте новую версию, сохраняя прежние теги и файлы.
