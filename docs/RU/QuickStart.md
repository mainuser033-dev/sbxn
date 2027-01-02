# Быстрый старт

[English](../EN/QuickStart.md) · [Русский](./QuickStart.md)

## Требования

- Тулчейн Rust (stable) для сборки `sbxn`.
- Docker CLI в `PATH` для `sbxn up`, `sbxn down`, `sbxn` и pass-through команд. `connect`, `disconnect`, `status`, `agents` и `tools` работают без Docker.
- Каталог базы знаний необязателен. Для `sbxn connect` он должен содержать `agent-memory/00-core.md`.

## Сборка

```sh
cargo build
```

Бинарник появится в `target/debug/sbxn`. Для удобства добавьте его в `PATH` как `sbxn` или запускайте примеры ниже через `./target/debug/sbxn`.

## Настройка проекта

Выберите агента в глобальном профиле. Агенты подключаются по выбору, по умолчанию не установлен ни один:

```sh
sbxn agents set opencode
```

Привяжите текущий проект к базе знаний. До явного подключения база отключена:

```sh
sbxn connect ../knowledge-base
```

Задайте пользовательскую базу по умолчанию вместо привязки проекта — её наследуют проекты без собственной привязки:

```sh
sbxn connect --default ../knowledge-base
```

Отключите базу знаний для текущего проекта или очистите значение по умолчанию:

```sh
sbxn disconnect
sbxn disconnect --default
```

`sbxn connect` только проверяет и сохраняет привязку и никогда не собирает образы.

## Запуск песочницы

Выполните reconcile образов и контейнера проекта без входа в контейнер:

```sh
sbxn up
```

Выполните reconcile и откройте интерактивный shell в `/workspace`:

```sh
sbxn
```

Выполните reconcile и запустите pass-through команду:

```sh
sbxn git status
```

При первом запуске собираются базовый образ, образ выбранных агентов и образ проекта, если их отпечатки отсутствуют или устарели.

Запустите отдельный экземпляр контейнера с тем же workspace и состоянием агентов:

```sh
sbxn -i second
sbxn up -i second
```

Удалите один экземпляр или все контейнеры проекта, не затрагивая файлы workspace и состояние агентов:

```sh
sbxn down -i second
sbxn down --all
```

## Далее

- [Справочник CLI](./CLI.md)
- [Интеграция с базой знаний](./KnowledgeBase.md)
- [Агенты](./Agents.md)
- [Диагностика](./Troubleshooting.md)
