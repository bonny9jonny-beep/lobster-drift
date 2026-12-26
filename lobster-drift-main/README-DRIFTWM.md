# Lobster Drift для driftwm — готовая сборка с изменениями

Это исходники Lobster Drift с поддержкой driftwm (холст вместо воркспейсов). Подробное руководство —
`docs/driftwm.md`. Здесь — что добавлено, как запустить и что проверено.

## Что добавлено

- `crates/lobster-common/src/driftwm.rs` — IPC-клиент driftwm: снимок состояния, подписка на
  изменения (с опросом как запасным вариантом), команды `Camera` и `Focus`.
- `crates/lobster-common/src/alt_tab.rs` — композитор `DriftWm`: определение, конфиг, конфликты Alt+Tab.
- `crates/lobster-ui/src/desktop/canvas.rs` — бейдж координат/масштаба и миникарта холста в баре
  (модуль `canvas`), с подписями окон там, где хватает места.
- `lobster-ctl canvas arrange` расставляет обычные окна в сетку без наложений по явной команде.
- Переключатель Alt+Tab Lobster Drift фокусирует окна через IPC driftwm.
- Шпаргалка хоткеев читает биндинги driftwm (дефолты из `/etc/driftwm/config.reference.toml`).
- `deploy/lobster-drift.toml` — шаблон конфига driftwm с биндингами `lobster-ctl`.
- `docs/driftwm.md` — руководство;
- Правки: `compconf.rs`, `corners.rs`, `compedit.rs`, `bar.rs`, `panel.rs`, `wintrack.rs`,
  `config.rs` (модуль `canvas` в `BAR_MODULES`), `deploy/install.sh`, `deploy/portal/lobster.portal`.

## Запуск

Бинарники в архив не включены. Соберите и установите их из исходников: `./deploy/install.sh`
(собирает release `lobsterd`, `lobster-ui`, `lobster-ctl`).

```sh
./deploy/install.sh                      # собирает release и ставит lobsterd, lobster-ctl, lobster-ui
systemctl --user enable --now lobsterd
mkdir -p ~/.config/driftwm && cp deploy/lobster-drift.toml ~/.config/driftwm/config.toml
driftwm msg action reload-config
```

Модуль `canvas` в бар добавляется в настройках Lobster Drift (или в `bar.left` файла
`~/.config/lobster/config.json`, например `"left": ["launcher", "workspaces", "canvas"]`).

## Что проверено

- `cargo check --workspace` — без ошибок и предупреждений.
- Тесты: driftwm (IPC, парсинг, опрос), alt_tab, keybinds (включая шаблон), canvas (клики, Y, zoom).
- Живой driftwm 0.21.1 (вложенный, под Xvfb): протокол IPC как в спецификации; клиент читает
  состояние, фокусирует окно и панорамирует камеру.
- Живой `lobster-ui` в сессии driftwm: бар с воркспейсами (закладки), бейджем и миникартой;
  клик по миникарте панорамирует камеру.
- Живой Alt+Tab Lobster Drift (`lobsterd`, `lobster-ctl switcher next`) с двумя одинаковыми окнами:
  фокус переходит в обе стороны, камера подводится к окну.
- Переключение исправлено: окно активируется протоколом, а не поиском по заголовку
  (поиск путал одинаковые окна).

## Исправлено в этом проходе

- Миникарта больше не масштабируется при панорамировании: границы строятся по окнам, слоям и
  началу координат, а рамка экрана обрезается по краям. Повторный клик в ту же точку попадает
  в ту же точку холста (проверено на живом баре).
- Ширина бейджа фиксирована: раньше более длинные координаты сдвигали миникарту под курсором.
- Бейдж не показывает «-0».
- Тест `test_load_keybinds_live` помечен `#[ignore]`: ему нужна живая сессия Mango.

## Виджеты рабочего стола (новое)

- На driftwm виджеты — окна `lobster-widget-*`, закреплённые к экрану при запуске; на другие
  композиторы поведение прежнее (layer-shell).
- `widget = true` в шаблоне: ниже обычных окон, вне Alt+Tab.
- Не сделано: переключатель режима «на холсте / на экране» (правое меню) и перетаскивание левой
  кнопкой; сохранение позиций после перезапуска driftwm.
- Клик по виджету отдаёт ему клавиатурный фокус — поведение driftwm для виджетов.

## Исправлено во втором проходе

- Переключение (`pan_to_activated`): протокол активирует окно, поток ждёт стабильного фокуса
  (40 мс, не дольше 500 мс) и делает один `Focus`. Быстрые повторные Alt+Tab побеждает последний
  запрос; выбор уже сфокусированного окна подводит камеру к нему.
- `lobsterd` не спамит лог, пока нет Wayland-сокета: ждёт его без спавна, а при повторных быстрых
  падениях `lobster-ui` паузы растут 5, 10, 20, 40, 60 с.
- `install.sh` пишет `driftwm-portals.conf` (ScreenCast и Screenshot идут в Lobster Drift), даже если
  установка запущена не из сессии driftwm, и выбирает шаблон по `XDG_CURRENT_DESKTOP`.
- `deploy/lobster-drift.toml` проверен штатным `driftwm --check-config`: все 18 биндов принимаются
  без предупреждений.

## Известные ограничения

- Закреплённые окна (`pinned`) на миникарте — приближённо.
- Редактор хоткеев и правил окон Lobster Drift для driftwm выключен.
- Cargo должен понимать `Cargo.lock` v4 (Rust 1.78 и новее).
- Строки `device batteries` / `lobsterd/battery` в логе идут из существующего кода, когда нет
  системной шины D-Bus (в контейнере без неё повтор каждые ~10 с). Не связано с driftwm.
- Задержка коммита Alt+Tab в тестовом стенде с синтетическим `xdotool` около 3 секунд; подводка
  камеры после смены фокуса занимает около 10 мс. На реальном железе проверить отдельно.
- Тесты `cairo_backend` (декодирование SVG) требуют загрузчика SVG для gdk-pixbuf
  (пакет `librsvg2-common`).


## Обои (lobster-wallpaper)

- Пакеты обоев: `crates/lobster-wallpaper`, примеры в `examples/wallpapers/`
  (`eye`, `combo`, `video-loop`, `asciieye`). Подключение: `wallpaper_pack` в
  `~/.config/lobster/config.json`, после чего `lobsterd` запускает `lobster-wallpaper present`.
- `asciieye`: процедурный глаз (MIT, см. `LICENSE.asciieye`).
  Порт математики, не пиксельная копия; печать кандзи и клики не перенесены.
- Видеофон (`kind = "video"`) декодирует `lobster-video` в отдельном процессе.
- Исправлено: `lobster_common::video::VideoStream` падал, если память кадров получала номер fd 3
  (dup2 + CLOEXEC). Теперь декодеру передаётся номер памяти.
