---
id: TASK-55
title: Випуск 0.5.0
status: Done
assignee: []
created_date: '2026-11-28T18:29:45Z'
updated_date: '2026-11-29T12:30:04Z'
labels:
  - release
  - model-sonnet
  - effort-medium
milestone: m-10
dependencies:
  - TASK-43
  - TASK-54
  - TASK-56
  - TASK-57
  - TASK-58
  - TASK-59
  - TASK-60
  - TASK-63
  - TASK-64
  - TASK-65
  - TASK-66
  - TASK-67
  - TASK-68
  - TASK-69
references:
  - DEVELOPMENT.md
  - CHANGELOG.md
priority: medium
type: task
ordinal: 20500
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Випуск з новими можливостями: клавіші для папки записів, профілів, налаштувань і меню трея, повний шлях у полі теки й довідка (TASK-43); теги з назвою профілю й датою у файлах Opus, MP3 і FLAC (TASK-54).

Також оновлено бібліотеки без змін для користувачів: TASK-56, TASK-57, TASK-58, TASK-59, TASK-60 і TASK-63 (Paraglide 3).

Порядок випуску — у `DEVELOPMENT.md`, так само як для 0.4.2 (TASK-53). Push і запуск workflow потребують дозволу власника.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Версія 0.5.0 стоїть у `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` і `src-tauri/Cargo.lock`; `just check` проходить
- [x] #2 Повний `just smoke` проходить на збірці випуску (відомий нестійкий крок DRAFT-10 — після повтору свого сценарію)
- [x] #3 `CHANGELOG.md` має розділ 0.5.0 лише зі змінами, помітними користувачам; опис релізу на GitHub — той самий розділ
- [x] #4 Реліз завершено командою `git flow release finish 0.5.0 --notag`: `main` і `develop` містять реліз, а тег `v0.5.0` створив Release workflow
- [x] #5 GitHub Release v0.5.0 містить `AudioCaptor.exe`; завантажений файл показує версію 0.5.0
- [x] #6 Маніфест Scoop показує 0.5.0 після запуску Excavator; після `scoop update audiocaptor` профілі й налаштування користувача на місці
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Усі локальні перевірки проходять: `just check`
- [x] #2 Новий або змінений текст інтерфейсу є англійською й українською: у `messages/en.json` і `messages/uk.json`, а підписи меню трея — у `src-tauri/src/tray.rs`
- [x] #3 Зміни в інтерфейсі, фокусі, діалогах чи оголошеннях перевірено з клавіатури і з NVDA (якщо задача їх містить)
- [x] #4 Документацію оновлено там, де змінилася поведінка чи порядок роботи (README.md, README_UK.md, DEVELOPMENT.md)
- [x] #5 CHANGELOG.md оновлено: лише зміни, помітні користувачам (без подробиць про інструменти, тести, CI чи збірку)
<!-- DOD:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-11-28: за рішенням власника в етап додано оновлення бібліотек із DRAFT-2 (TASK-56…TASK-60); випуск чекає й на них.

2026-11-28: за рішенням власника в етап додано TASK-63 (Paraglide 3, колишня DRAFT-7); випуск чекає й на неї.

2026-11-29, головна сесія (рішення власника): оновлення залежностей 0.5.0 (TASK-56, TASK-57, TASK-58, TASK-59, TASK-60, TASK-63) вливаються в develop після `just check`, без смоуку, і лишаються відкритими. Коли всі злиті, — один повний `just smoke` з NVDA і один запуск CI вручну (обидва з дозволу власника); якщо все гаразд, ці задачі закриваються разом, а падіння стає задачею-вадою до випуску. Це окремий крок перед цим випуском, не сам випуск.

2026-11-29: за рішенням власника в етап додано TASK-64 (вихідний логотип 1024×1024 у репозиторії); випуск чекає й на неї.

2026-11-29: за рішенням власника в етап додано TASK-69 (розмір exe у релізі й швидкість збірки під час розробки); випуск чекає й на неї.

2026-11-29: Фінальна перевірка 0.5.0 (2026-11-29, develop 28a60aa, exe зібрано о 13:05 після останнього коміту): повний `just smoke` — 157 кроків з 158, 360 з 362 перевірок NVDA; впав лише відомий нестійкий крок 4 сценарію `record` (Alt+S: «недоступно | документ | застосунок», DRAFT-10); за згодою власника повтор `just smoke record` — 17 з 17, 41 з 41. Журнал тестової копії без помилок і попереджень. Ручний CI на develop: https://github.com/ruslan-rv-ua/AudioCaptor/actions/runs/46255411249 — success. Власник прийняв і вирішив закрити задачі оновлень разом. Задачі оновлень TASK-56…TASK-60, TASK-63 і TASK-69 закрито разом.

2026-11-29, головна сесія (робила випуск сама: власник працював через Remote Control).
- Гілка `release/0.5.0`, коміт c533891: версія 0.5.0 у `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` і `src-tauri/Cargo.lock`; CHANGELOG — розділ `## [0.5.0] — 2026-11-29` і посилання. `just check` пройшов (171 тест, перевірка перекладів 158 текстів).
- Повний `just smoke` на збірці випуску (exe 13:30, версія 0.5.0): 157 кроків з 158, 360 з 362 перевірок NVDA; впав лише відомий нестійкий крок 4 сценарію `record` (Alt+S: «недоступно | документ | додаток», DRAFT-10). За згодою власника повтор `just smoke record`: 16 з 17 — той самий крок упав і вдруге; у журналі NVDA ті самі помилки `VBufBackend_t::terminate` після закриття попередньої копії. Хвилиною раніше на exe develop з тим самим кодом повтор `record` пройшов 17 з 17. Власник вирішив зарахувати як є.
- Пробний Release на `release/0.5.0`: https://github.com/ruslan-rv-ua/AudioCaptor/actions/runs/46258863409 — success (publish пропущено).
- `git flow release finish 0.5.0 --notag`; `main` і `develop` відправлено; гілки випуску на GitHub уже не було.
- Справжній Release на `main`: https://github.com/ruslan-rv-ua/AudioCaptor/actions/runs/46260730912 — success; тег `v0.5.0` на c533891, реліз з `AudioCaptor.exe` (4 738 560 байтів, SHA256 dd552d7b…4ea3), опис — розділ 0.5.0 з CHANGELOG. Завантажений exe: ProductVersion і FileVersion 0.5.0.
- Excavator вручну (з дозволу власника): https://github.com/ruslan-rv-ua/scoop-bucket/actions/runs/46262318569 — маніфест 0.5.0, хеш збігається. `scoop update audiocaptor` 0.4.2 → 0.5.0 на ПК власника (з його дозволу): 5 файлів `persist\audiocaptor\AudioCaptor-data` (settings.json і записи, без logs) до й після однакові за SHA256. Програму зі Scoop не запускали. Стара версія 0.4.2 лишилася в `C:\scoop\apps\audiocaptor` (її прибирає `scoop cleanup`).
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Випущено AudioCaptor 0.5.0: клавіші для папки записів, профілів, налаштувань і меню трея (TASK-43), теги в Opus, MP3 і FLAC (TASK-54), Alt-клавіші за будь-якої розкладки (TASK-65), тема зі списку (TASK-66), перший профіль «Мої записи» / «My recordings» (TASK-67), жовта кнопка «Пауза» (TASK-68); оновлені бібліотеки (TASK-56…TASK-60, TASK-63), вихідний логотип (TASK-64) і менший exe — 4,74 МБ замість 5,51 (TASK-69). Реліз https://github.com/ruslan-rv-ua/AudioCaptor/releases/tag/v0.5.0, тег створив Release workflow, Scoop роздає 0.5.0 з правильним хешем, дані користувача після `scoop update` ті самі. Перевірено: `just check`, пробний і справжній Release, повний `just smoke` — 157 з 158; відомий нестійкий крок 4 сценарію `record` (DRAFT-10) упав і при повторі, власник зарахував як є.
<!-- SECTION:FINAL_SUMMARY:END -->
