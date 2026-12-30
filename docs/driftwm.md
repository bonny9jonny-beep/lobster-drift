# Lobster Drift на driftwm

[driftwm](https://github.com/malbiruk/driftwm) — Wayland-композитор с бесконечным 2D-холстом вместо
воркспейсов. Lobster Drift работает на нём как обычный шелл: панель, лаунчер, уведомления, трей, звук,
экран блокировки и `lobster-ctl` — без изменений. Добавлено то, что относится к холсту:

- **бейдж** на панели с координатами камеры и масштабом (`0, 0 · 1.0x`); клик возвращает камеру
  в `[0, 0]`;
- **миникарта** холста на панели: окна, рамка экрана (viewport), виджеты, окна, закреплённые
  на экране (`pinned`), и полноэкранные окна (`fullscreen`). Клик по окну фокусирует его, клик по
  пустому месту панорамирует камеру туда;
- **Alt+Tab через Lobster Drift** (опционально): переключатель Lobster Drift можно привязать к любой клавише;
- **шпаргалка хоткеев** (`lobster-ctl keybinds`) читает биндинги driftwm, включая дефолты из
  установленного `config.reference.toml`.

## Требования

- driftwm из ветки `main` с IPC (`driftwm msg`, подписка `Subscribe`). Проверено на 0.21.1.
  Старые версии, где нет `Subscribe`, работают через опрос раз в полсекунды: холст обновляется,
  но чуть медленнее.
- Rust 1.88+ для сборки Lobster Drift (`cargo build --release`), системные библиотеки как для обычного Lobster Drift
  (cairo, pango, pipewire и т.д., см. `docs/INSTALL.md`).

## Установка

```sh
git clone https://github.com/bonny9jonny-beep/lobster-drift.git && cd lobster
./deploy/install.sh                      # собирает и ставит lobsterd, lobster-ctl, lobster-ui и т.д.
systemctl --user enable --now lobsterd     # один раз; дальше lobsterd стартует с сессией
```

Конфиг driftwm. Если у вас ещё нет `~/.config/driftwm/config.toml`:

```sh
mkdir -p ~/.config/driftwm
cp deploy/lobster-drift.toml ~/.config/driftwm/config.toml
```

Если конфиг уже есть, скопируйте строки из секции `[keybindings]` файла `deploy/lobster-drift.toml`
в свой `[keybindings]` (второй заголовок `[keybindings]` в одном файле не допускается).

Проверить и перечитать:

```sh
driftwm --check-config
driftwm msg action reload-config
```

`lobsterd` можно запускать и раньше driftwm: пока нет Wayland-сокета, он ждёт, не спамя лог, и
поднимает `lobster-ui` сам, когда композитор появился.

`lobsterd` не нужно добавлять в `autostart`: `deploy/lobsterd.service` привязан к
`graphical-session.target`, который поднимает `driftwm.service`.

## Бейдж и миникарта

Оба элемента появляются, когда в панели есть модуль `canvas` (в настройках панели он называется
«driftwm Canvas»). Вне driftwm модуль ничего не занимает.

| Что | Как работает |
| --- | --- |
| Бейдж `X, Y · Zx` | Координаты камеры активного выхода (Y вверх, как у driftwm) и масштаб. Клик: камера в `[0, 0]` (`{"Camera": [0, 0]}`). |
| Окно на миникарте | Клик: `{"Focus": id}`. Driftwm сам панорамирует камеру к окну, если оно не полностью видно. |
| Пустое место | Клик: `{"Camera": [x, y]}`, камера центрируется в этой точке холста. |
| Рамка viewport | Экран активного выхода; тонкие рамки — остальные выходы. |
| Закреплённые окна | Контур в области экрана, где окно закреплено. Положение пересчитывается через масштаб выхода. |
| Полноэкранное окно | Заливка viewport выхода; клик по ней фокусирует окно. |
| Window label | `app_id` (or the title when `app_id` is empty) inside the rectangle when the minimap has enough room; clicking still focuses the window. |

Миникарта масштабирует всё, что видно на холсте, так что при одном окне она показывает окно
крупно, а при многих — весь холст с отступом.

## Визуальные эффекты

**Shell Effects** работают на любом Wayland-комpositor и не зависят от effects IPC driftwm: spring
overshoot и damping для popups, уведомлений и launcher entries, alpha glass с solid fallback,
anti-aliased rounded corners и статичный surface dither. Их настройки находятся в Settings → Look →
Shell Effects и сохраняются в `~/.config/lobster/config.json`.

**Window Effects** — отдельная optional adapter-секция для shader (`none`, `wobbly`, `bubble`,
`crisp_sdr`), window physics и SDR color. `CompositorBackend` проверяет capabilities один раз при
старте daemon и при открытии Settings/Control Centre; capability polling не используется. Если stock
DriftWM не поддерживает effects IPC, только window-level controls скрываются и показывается короткая
note — shell effects продолжают работать, а сбой не критичен. Команды `set_color`, `set_physics` и
`set_shader` отправляются только при соответствующем capability flag.

Плитка **DriftWM** в Control Centre использует тот же adapter. DCI-P3 доступен только когда
compositor сообщает color control и требует соответствующе управляемой P3-панели.

## Arranging windows

`lobster-ctl canvas arrange` lays out normal driftwm windows in a grid around the active output:
normal windows do not overlap each other and have a gap between them. Widgets, suspended windows, `pinned` windows
and fullscreen windows are left alone; window sizes are not changed. The command moves windows only
when invoked explicitly and then returns the camera to the active output.

Add a binding to `~/.config/driftwm/config.toml` if you want a shortcut:

```toml
"mod+alt+t" = "spawn lobster-ctl canvas arrange"
```

## Alt+Tab

По умолчанию Alt+Tab остаётся у driftwm: встроенное переключение по недавности (MRU), с выбором
при отпускании клавиши. Это ничего не ломает и не требует настройки.

Переключатель Lobster Drift можно повесить на другую клавишу (в `[keybindings]`, см. закомментированные
строки в `deploy/lobster-drift.toml`):

```toml
"mod+tab" = "spawn lobster-ctl switcher next"
"mod+shift+tab" = "spawn lobster-ctl switcher prev"
```

Или сделать его основным Alt+Tab, заменив дефолт driftwm:

```toml
"alt+tab" = "spawn lobster-ctl switcher next"
"alt+shift+tab" = "spawn lobster-ctl switcher prev"
```

Окно, выбранное переключателем Lobster Drift, активируется протоколом wlr-foreign-toplevel: это точно то окно,
которое выбрано. Затем driftwm через IPC панорамирует камеру к его фокусу. Два окна с одинаковыми
`app_id` и заголовком различаются корректно.

## Что переопределяет шаблон

Биндинги Lobster Drift заменяют дефолты driftwm в трёх местах:

- `Print`, `shift+Print`: driftwm делает скриншоты через `grim`, Lobster Drift — своим оверлеем;
- `XF86AudioRaiseVolume`, `XF86AudioLowerVolume`: driftwm вызывает `wpctl`, Lobster Drift показывает OSD;
- `XF86MonBrightnessUp`, `XF86MonBrightnessDown`: driftwm вызывает `brightnessctl`, Lobster Drift — OSD.

Чтобы вернуть дефолт, удалите соответствующую строку из своего конфига.

## Виджеты рабочего стола

На driftwm виджеты (часы, календарь, медиа, трей, ...) — это окна с `app_id` `lobster-widget-<имя>`,
а не layer-поверхности. Каждый при запуске закреплён к экрану (`pinned`): он стоит на месте, когда
вы двигаете холст. Правило `widget = true` в шаблоне `deploy/lobster-drift.toml` ставит их под
обычные окна и исключает из Alt+Tab и списка окон.

Клик по виджету отдаёт ему клавиатурный фокус (так работает driftwm для виджетов). Переключение
режима «на холсте / на экране» и перетаскивание левой кнопкой пока не реализованы.

## Порталы

`install.sh` ставит `~/.config/xdg-desktop-portal/driftwm-portals.conf`: скриншоты и демонстрация
экрана идут в Lobster Drift, остальное — в GTK. Файл в `~/.config` имеет приоритет над файлом driftwm
в `/usr/share`, который отдаёт `ScreenCast` и `Screenshot` в `wlr`.

## Шпаргалка хоткеев

`lobster-ctl keybinds` (или `Mod+Alt+/`) показывает биндинги driftwm, сгруппированные по смыслу:
«Lobster Drift», «Apps», «Canvas», «Windows», «Session». Читаются:

1. дефолты из `/etc/driftwm/config.reference.toml`, если файл установлен (закомментированные
   строки `# "mod+d" = "exec-launcher"`);
2. активные строки `[keybindings]` из `~/.config/driftwm/config.toml`, которые переопределяют
   дефолты; значение `"none"` убирает бинд;
3. `disable_defaults = ["keys"]` отключает дефолты целиком.

Модификатор `mod` показывается как `mod_key` из конфига (по умолчанию `SUPER`).

## Ограничения

- Редактор хоткеев и правил окон Lobster Drift (Settings → Shortcuts / Window Rules) для driftwm пока
  выключен: его формат — TOML (`[[window_rules]]`), редактор его не пишет. Правила задаются
  вручную в `config.toml` (см. `docs/window-rules.md` в driftwm).
- Миникарта показывает фокус и положение, но не миниатюры окон.
- Воркспейсы на панели: driftwm экспортирует закладки (bookmarks) как воркспейсы через
  `ext-workspace-v1`. Модуль «Workspaces» показывает их, клик переводит камеру к закладке.
- Положение закреплённых окон (`pinned`) — приближённое: driftwm даёт его в координатах правила, Lobster Drift
  переводит в холст по масштабу выхода. На миникарте это рамка, а не точная позиция.

## Диагностика

```sh
driftwm msg state                  # камера, окна, выходы; видно app_id и id
echo "$DRIFTWM_SOCKET"; echo "$XDG_RUNTIME_DIR/driftwm/ipc-$WAYLAND_DISPLAY.sock"
journalctl --user -u lobsterd -f     # логи Lobster Drift
```

Если бейдж и миникарта пустые, проверьте, что `lobsterd` запущен, а сокет существует (его путь
выше). Подписка переподключается сама каждые три секунды после перезапуска driftwm.
