# Добавление агентского модуля

[English](../EN/AddingAnAgent.md) · [Русский](./AddingAnAgent.md)

Агентские модули — самостоятельные каталоги `agents/<id>/`. Скрипт сборки Rust сканирует каталог, проверяет манифест и генерирует реестр модулей и Dockerfile-фрагменты для выбранных агентов. Редактировать общий файл реестра не нужно.

## Шаги

1. Создайте `agents/<id>/`, используя только строчные латинские буквы, цифры и дефисы. Имя каталога должно совпадать с `id` в манифесте.
2. Добавьте `agent.toml`:

   ```toml
   id = "example"
   name = "Example Agent"
   status = "partial" # implemented | partial | planned
   summary = "Краткое описание для sbxn agents"
   ```

3. Добавьте `mod.rs` со `static MODULE`, реализующим `crate::agents::AgentModule`:

   ```rust
   use crate::agents::AgentModule;

   pub struct ExampleModule;

   pub static MODULE: ExampleModule = ExampleModule;

   impl AgentModule for ExampleModule {
       fn install_dockerfile(&self) -> &'static str {
           include_str!("install.dockerfile")
       }

       fn deploy_script(&self) -> &'static str {
           include_str!("deploy.sh")
       }
   }
   ```

4. Добавьте `install.dockerfile` только с инструкциями Dockerfile для установки CLI агента в образ агентов (например `RUN ...`). Учитывайте, что доступны базовый образ, инструменты из `/usr/local/bin/mise` и `bash`. Устанавливайте бинарники в `/usr/local/bin` и удаляйте временные загрузки.
5. Добавьте `deploy.sh`. Он запускается при старте контейнера из `/usr/local/bin/sbxn-entrypoint`, должен быть идемпотентным и корректно работать при `SBXN_KB_ENABLED=0` (удалять ранее созданные адаптером файлы и симлинки). При `SBXN_KB_ENABLED=1` читайте read-only базу знаний из `${SBXN_KB_DIR:-/opt/sbxn/kb}` и следуйте `knowledge-base/README.md`: дословная копия core там, где провайдер не раскрывает `@`-импорты, flat-симлинки скиллов в нативном каталоге провайдера, слияние с существующими настройками пользователя без перезаписи, никаких секретов в файлах и логах. Используйте управляемые маркеры, чтобы повторный запуск не дублировал содержимое.
6. Проверьте сборку и появление модуля в реестре:

   ```sh
   cargo test
   cargo run -- agents list
   bash -n agents/<id>/deploy.sh
   ```

7. Обновите [Agents](./Agents.md), [Agents (English)](../EN/Agents.md) и документацию/тесты агента. Английская и русская версии должны совпадать по смыслу.

## Правила

- Агентские модули не содержат инструменты проекта: они относятся к слоям mise (`base`, `profile`, `project`) или к bootstrap базового образа.
- Не добавляйте учётные данные и секреты провайдеров в манифесты, скрипты и образы.
- Реализуйте агентов только в согласованном приоритете (OpenCode, Claude, Codex, Antigravity) и только по явной команде пользователя.
- Модуль с известными пробелами должен иметь `status = "partial"` и перечислять пробелы в файлах статуса.
