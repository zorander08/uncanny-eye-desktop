# UNCANNY EYE — Windows-приложение и ИИ-агенты

В этой папке лежит десктопная версия «Франкенштейна» v4.3: то же Rust/WASM-ядро и
React-интерфейс, но упакованные в Windows-приложение (Tauri 2) в духе Kando —
прозрачный плавающий глаз с радиальным колесом эмоций, треем и локальным API для
ИИ-агентов.

## Быстрый запуск

1. Запусти **`desktop-build\uncanny-eye-desktop.exe`**.
2. На экране появится прозрачный круглый оверлей с глазом (поверх всех окон).
3. В системном трее появится иконка приложения с меню:
   - «Открыть панель управления» — полная панель (Inspector, консоль, API);
   - «Показать / скрыть глаз»;
   - «Колесо эмоций»;
   - «Сквозные клики (click-through)» — глаз перестаёт перехватывать мышь;
   - «Выход».
4. Приложению нужен Microsoft Edge WebView2 (уже есть в Windows 10/11).
   Файл не подписан, поэтому SmartScreen может спросить подтверждение:
   «Подробнее» → «Выполнить в любом случае».

## Управление глазом

| Действие | Что делает |
|---|---|
| Перетаскивание мышью | Перемещает оверлей по экрану |
| ПКМ по глазу | Открывает/закрывает колесо из 15 эмоций |
| Кнопка `✦` снизу | То же колесо эмоций |
| Клик по эмоции на колесе | Мгновенно показывает эмоцию |
| Кнопка `◉` | Заставляет моргнуть |
| Кнопка `⚙` или двойной клик | Открывает полную панель управления |
| Трей → click-through | Пропускает клики сквозь глаз (выключается там же в трее) |

Доступные эмоции: `neutral`, `shock`, `love`, `strongly-in-love`, `rage`,
`fear`, `focus`, `disgust`, `sadness`, `sleepy`, `hunt`, `dream`,
`curiosity`, `suspicion`, `awe`.

## Управление для ИИ-агентов

Когда приложение запущено, оно поднимает локальный HTTP API на
`http://127.0.0.1:47821` (только localhost, CORS разрешён).

Проверка:

```powershell
Invoke-RestMethod http://127.0.0.1:47821/health
```

### Эндпоинты

| Метод | Путь | Описание |
|---|---|---|
| GET | `/health` | Статус приложения и подключение UI |
| GET | `/state` | Текущее состояние (эмоция, интенсивность, внешность…) |
| GET | `/emotions` | Список доступных эмоций |
| GET | `/commands` | Самодокументация API |
| POST | `/command` | Универсальная команда `{ "action": ... }` |
| POST | `/emotion` | `{ "emotion": "awe", "intensity": 0.9 }` |
| POST | `/gaze` | `{ "x": 0.4, "y": -0.1 }` (от -1 до 1) |
| POST | `/blink` | `{ "double": false, "slow": 1.0 }` |
| POST | `/config` | `{ "pupilShape": "expressive", "iris": "celestial-jade", "light": 0.7 }` |

Примеры:

```powershell
# показать эмоцию
Invoke-RestMethod -Method Post -Uri http://127.0.0.1:47821/emotion `
  -ContentType 'application/json' -Body '{"emotion":"suspicion","intensity":0.9}'

# посмотреть в сторону и моргнуть
Invoke-RestMethod -Method Post -Uri http://127.0.0.1:47821/gaze `
  -ContentType 'application/json' -Body '{"x":0.5,"y":-0.2}'
Invoke-RestMethod -Method Post -Uri http://127.0.0.1:47821/blink `
  -ContentType 'application/json' -Body '{}'

# сменить внешность
Invoke-RestMethod -Method Post -Uri http://127.0.0.1:47821/config `
  -ContentType 'application/json' -Body '{"pupilShape":"expressive","iris":"celestial-jade","anatomy":"feminine"}'
```

Действия в `POST /command`: `emotion`, `intensity`, `pulse_emotion`, `gaze`,
`blink`, `tear`, `startle`, `poke`, `reboot`, `reset`, `menu`, `command`,
`config`, `click_through`.

Если порт 47821 занят, задайте свой через переменную окружения
`UNCANNY_EYE_PORT`.

### CLI для агентов и людей

В комплекте есть лёгкий клиент `agent/eye.mjs` (Node.js) и обёртка
`agent/eye.cmd`:

```powershell
node agent\eye.mjs state
node agent\eye.mjs emotion awe 0.9
node agent\eye.mjs pulse suspicion 0.8 3
node agent\eye.mjs gaze 0.4 -0.1
node agent\eye.mjs blink
node agent\eye.mjs appearance pupilShape=expressive iris=celestial-jade
node agent\eye.mjs command "emotion curiosity"
node agent\eye.mjs menu
```

Или короче: `agent\eye.cmd emotion awe 0.9`.

### MCP-сервер (Claude Desktop, Cursor, Codex и др.)

Рядом лежит `desktop-build\uncanny-eye-mcp.exe` — MCP-сервер через stdio.
Он сам обращается к HTTP API запущенного приложения, поэтому **сначала
запустите `uncanny-eye-desktop.exe`**.

Инструменты MCP:

- `eye_set_emotion` — показать эмоцию (15 вариантов, интенсивность 0..1);
- `eye_pulse_emotion` — коротко вспыхнуть эмоцией и вернуться;
- `eye_set_gaze` — направить взгляд (`x`, `y` в -1..1);
- `eye_blink`, `eye_tear`, `eye_startle`, `eye_poke`, `eye_reset`;
- `eye_set_appearance` — анатомия, радужка, форма зрачка, режим рендера, свет,
  микро-анимации;
- `eye_command` — команда из встроенной консоли;
- `eye_get_state`, `eye_list_emotions`, `eye_toggle_menu`.

Пример для Claude Desktop (`claude_desktop_config.json`) или Cursor
(`.cursor/mcp.json`):

```json
{
  "mcpServers": {
    "uncanny-eye": {
      "command": "D:\\Downloads\\uncanny-eye\\07-windows-agent-eye\\desktop-build\\uncanny-eye-mcp.exe"
    }
  }
}
```

Для Codex (`~/.codex/config.toml`):

```toml
[mcp_servers.uncanny-eye]
command = "D:\\Downloads\\uncanny-eye\\07-windows-agent-eye\\desktop-build\\uncanny-eye-mcp.exe"
```

После сохранения конфига перезапустите агент/IDE. Примеры запросов агенту:

- «Покажи на глазу удивление/благоговение и посмотри вправо».
- «Сделай подозрительный прищур, потом моргни и смени радужку на celestial-jade».
- «Используй инструмент eye_set_emotion, чтобы показать rage, затем верни neutral».

## Сборка из исходников

```powershell
cd D:\Downloads\uncanny-eye\07-windows-agent-eye
npm install
npm run typecheck
npm run build
cargo build --release --manifest-path src-tauri\Cargo.toml
```

Затем скопируйте `uncanny-eye-desktop.exe` и `uncanny-eye-mcp.exe` из
`target\release` (или из вашего Cargo `target-dir`, у меня это
`C:\ActionRing2\target\release`) в `desktop-build\`.

Важно: в `src-tauri\Cargo.toml` включена фича `custom-protocol` по умолчанию —
она встраивает собранный `dist/index.html` внутрь exe. Без неё приложение
пытается открыть dev-сервер `localhost:5173` и показывает ошибку подключения.

## Тесты ядра

Rust/WASM-ядро и тесты остались от «Франкенштейна»:

```powershell
cd unified-rust
cargo test --workspace          # 25 тестов
cd ..
node --test tests/eye.test.mjs  # 5 тестов
node scripts/verify-wasm.mjs
```
