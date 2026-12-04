# NIHILIST

Маркет пресетов, которые заменяют фронтенд открытого сайта. Первый экран маркета приходит готовым HTML с сервера, дальше оболочка ходит за фрагментами. Кабинет догружается только после входа.

## Маркет

```bash
cd market
cargo run
```

Переменные: `PORT` (8080), `DATABASE_PATH`, `PUBLIC_BASE_URL`, `YANDEX_CLIENT_ID`, `YANDEX_CLIENT_SECRET`.

Публичный адрес — `https://nihilist.site`. Редирект Яндекса: `https://nihilist.site/auth/callback`.

На сервере лежит только бинарь `/opt/nihilist/marketplace`, база `/opt/nihilist/nihilist.db` и `/opt/nihilist/marketplace.env`. Пуш в `main` собирает бинарь в GitHub Actions и заменяет его по SSH. База, nginx и сертификат этим шагом не перезаписываются.

## Расширение

Скачайте `nihilist-extension.zip` из [релиза](https://github.com/super4el2005/nihilist/releases/latest), распакуйте и загрузите папку через `chrome://extensions` → «Загрузить распакованное».

До входа видна только кнопка Яндекса. После входа пресет из витрины применяется к текущей вкладке любого сайта. Новые пресеты создаются через ИИ-агента и NIHILIST Bridge. «Скопировать промпт» отдаёт агенту инструкцию скачать `bridge.rs`, собрать его через `rustc` и подключиться по MCP. Порт можно задать в расширении. Если он занят, агент занимает свободный и пишет, какой номер вписать.

## Bridge

```bash
rustc --edition 2021 bridge.rs -C opt-level=3 -o bridge
./bridge --port 3920
```

Без Cargo и без крейтов. Слушает только `127.0.0.1`.
