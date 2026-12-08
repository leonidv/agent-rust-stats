# agent-rust-stats

[English](./README.md) | **Русский**

`agent-rust-stats` показывает, сколько строк в Rust-проекте занимает основной код, а сколько — тесты. Команда `report` выводит все метрики, а `check` — только те файлы и функции, которые превышают заданные пороги.

## Установка

Понадобится [Rust и Cargo](https://rustup.rs/). Установите утилиту из crates.io:

```sh
cargo install agent-rust-stats --locked
```

Если вы скачали исходники, перейдите в папку с ними и выполните `cargo install --path . --locked`.

Проверьте установку: `agent-rust-stats --version`. Если команда не находится, убедитесь, что в `PATH` добавлен каталог программ Cargo (по умолчанию `~/.cargo/bin` на Linux и macOS).

## Первый отчёт

Откройте терминал в **проекте, который хотите проанализировать**, и запросите сводку по файлам — ничего настраивать не нужно:

```sh
agent-rust-stats report --entity file
```

В каждой строке отчёта `path` — имя файла, `non_test_loc` — число строк основного кода, `test_loc` — число строк тестов. Остальные поля — в [справочнике метрик](./METRICS.ru.md).

Чтобы **найти встроенные тесты, которые стоит вынести в отдельные модули**, добавьте в `rust-stats.toml` в корне workspace (или отдельного проекта):

```toml
[embedded-tests]
max_embedded_test_loc = 0
```

Затем выполните `agent-rust-stats check --rule embedded-tests`. Первыми в списке окажутся файлы с наибольшим объёмом встроенных тестов. Модули тестов, которые уже вынесены в отдельные файлы, в список не попадут.

## Команды

```text
agent-rust-stats init [--force]
agent-rust-stats report [ФАЙЛ_ИЛИ_ПАПКА] [--entity file|function] [--config ПУТЬ]
agent-rust-stats check  [ФАЙЛ_ИЛИ_ПАПКА] [--rule ПРАВИЛО[,ПРАВИЛО…]] [--config ПУТЬ]
```

| Аргумент | Что делает |
|---|---|
| `ФАЙЛ_ИЛИ_ПАПКА` | Один необязательный путь. Файл `.rs` — анализ только этого файла; папка — все исходники в ней и вложенных папках. Без пути — весь текущий Cargo-проект или workspace. |
| `--entity` | Только для `report`: `file` — сводка по файлам, `function` — функции и методы. Без фильтра выводятся обе группы со всеми метриками. |
| `--rule` | Только для `check`: имя одного правила или список через запятую. Без фильтра — все настроенные правила. |
| `--config` | Путь к TOML-файлу вместо `rust-stats.toml` в корне проекта. Для `report` и `check`. Выбор файла или папки не меняет конфигурацию и контекст модулей. `report` может работать без файла по умолчанию; явно указанный файл должен существовать. |

```sh
agent-rust-stats init # создать rust-stats.toml и установить скилл агента
agent-rust-stats report
agent-rust-stats report --entity file
agent-rust-stats report src/parser.rs --entity function
agent-rust-stats check
agent-rust-stats report src/parser/ --entity function     # функции в папке модуля
agent-rust-stats check crates/core/ --rule embedded-tests # встроенные тесты в папке крейта
agent-rust-stats check src/parser.rs --rule large-file,long-function --config refactor.toml
```

`init` создаёт стартовый `rust-stats.toml` и устанавливает встроенный скилл в `.agents/skills/agent-rust-stats/SKILL.md` в текущем каталоге. По умолчанию существующие файлы не перезаписываются. Добавьте `--force`, чтобы заменить их встроенными версиями; предыдущие версии сохранятся как `rust-stats.toml.bak` и `SKILL.md.bak` рядом с оригиналами. Каждая новая резервная копия заменяет предыдущую. Пример конфигурации — в [`examples/rust-stats.toml`](./examples/rust-stats.toml).

Область анализа определяется путём к файлам, а не именем Rust-модуля или Cargo-пакета. Например, если рядом лежат `src/parser.rs` и `src/parser/`, выбор файла исключает папку и наоборот.

## Правила и пороги

Правила встроены в утилиту. В конфигурации задаются только их пороги:

```toml
[embedded-tests]
max_embedded_test_loc = 80
max_embedded_test_percent = 50

[large-file]
max_file_length = 100

[long-function]
max_function_length = 60

[complex-function]
max_cyclomatic_complexity = 10
count_try_operator = false

[deep-nesting]
max_nesting_depth = 3

[many-parameters]
max_parameter_count = 7
```

- `embedded-tests` — отбирает файлы реализации по числу строк встроенных тестов или по их доле в `code_loc`. Достаточно превышения любого из заданных порогов; проценты сравниваются без округления. Чтобы найти все файлы со встроенными тестами, задайте только `max_embedded_test_loc = 0`. Сам по себе вынесенный тестовый модуль и его объявление через `mod tests;` нарушением не считаются. На файл выводится одна строка, даже если превышены оба порога; первыми идут файлы с наибольшим числом строк встроенных тестов.
- `large-file` — сравнивает `non_test_loc` файла с `max_file_length`. При максимуме 100 файл со 100 строками в выборку не попадает, а со 101 — попадает.
- `long-function` — сравнивает `code_loc` функции с `max_function_length`.
- `complex-function` — сравнивает `cyclomatic_complexity` с `max_cyclomatic_complexity`.
- `deep-nesting` — сравнивает наблюдаемую глубину вложенности `max_nesting_depth` с настроенной.
- `many-parameters` — сравнивает число параметров `parameter_count` с `max_parameter_count`.

Четыре правила для функций (`long-function`, `complex-function`, `deep-nesting`, `many-parameters`) применяются только к функциям и методам с ролью `non_test`. Значение, равное порогу, считается пройденным.

Неуказанный порог не проверяется. Если ни один порог не задан, `check` сообщит об ошибке конфигурации — а не о том, что всё в порядке. Неизвестные имена правил и ключи конфигурации тоже считаются ошибкой.

`[complex-function].count_try_operator` по умолчанию `false`. Поставьте `true`, чтобы прибавлять по единице за каждый обработанный `?` — и в `report`, и в `check`. Это не порог и не включает правило `complex-function` само по себе. Подробнее — в [описании метрик функций](./METRICS.ru.md#сложность-вложение-и-параметры).

## Вывод и коды завершения

[Справочник формата вывода](./OUTPUT.ru.md) описывает структуру таблиц, типы полей и поведение при пустом результате. В `stdout` попадают только данные в формате TOON; диагностические сообщения — в `stderr`. Каждый результат `check` содержит имя правила, файл, функцию или метод (если применимо), измеренное значение и превышенный порог.

| Код `check` | Что означает |
|---|---|
| `0` | Ни одна сущность не превысила выбранные пороги. |
| `1` | Пороги превышены. Полный отчёт — в `stdout`. |
| `2` | Проверка не удалась, например из-за ошибки в конфигурации. |

## Лицензия

`agent-rust-stats` распространяется под [GNU General Public License версии 3](./LICENSE) (`GPL-3.0-only`).
