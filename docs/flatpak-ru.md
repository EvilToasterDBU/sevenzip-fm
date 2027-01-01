# Как публиковать SevenZip FM через Flatpak

Программа уже доступна через [подписанный репозиторий проекта](https://sevenzip.toshta.su/sevenzip.flatpakrepo). Для появления в поиске Flathub предусмотрена отдельная проверка. В обоих случаях идентификатор приложения — `io.github.EvilToasterDBU.SevenZipFM`.

## 1. Установить и проверить версию с сайта

На Arch Linux и CachyOS установите инструменты.

```bash
sudo pacman -S --needed flatpak git
```

Подключите Flathub для среды выполнения Freedesktop. Скачайте открытый ключ проекта.

```bash
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
curl -fsSLo sevenzip.asc https://sevenzip.toshta.su/packages.asc
gpg --show-keys --fingerprint sevenzip.asc
```

Сверьте отпечаток с ключом из [репозитория исходников](https://github.com/EvilToasterDBU/sevenzip-fm/blob/main/site/packages.asc). Ожидается `10E1 742F B9C8 398A 4307 A006 E5F2 A58A 9428 09A3`. После сверки подключите источник и установите приложение.

```bash
flatpak remote-add --user --if-not-exists --gpg-import=sevenzip.asc sevenzip https://sevenzip.toshta.su/flatpak/
app=io.github.EvilToasterDBU.SevenZipFM
flatpak remote-ls --user --arch='*' sevenzip --columns=ref
flatpak install --user sevenzip "$app"
flatpak run "$app"
```

Для проверки перевода закройте окно между запусками.

```bash
flatpak run --env=LANGUAGE=en "$app"
flatpak run --env=LANGUAGE=ru "$app"
```

Проверьте создание ZIP, извлечение и открытие файлов из домашнего каталога. Плагин Dolphin устанавливается отдельно в системе. Обновление уже установленного приложения выполняется так.

```bash
flatpak update --user "$app"
flatpak info --user "$app"
```

## 2. Выпускать новые версии в свой репозиторий

1. Обновите версию в Cargo.toml и Cargo.lock. Добавьте дату и описание выпуска в AppStream XML в `packaging/flatpak`. При изменении зависимостей Rust обновите `cargo-sources.json`. Проверьте версии и SHA-256 внешних исходников. Подробнее в [инструкции по релизам](releases.md).
2. Выполните `cargo test --locked -- --include-ignored` в графическом сеансе. Отправьте проверенный коммит в main и убедитесь, что его хеш совпадает с origin/main.
3. Для следующего релиза, например 0.1.2, выполните команды ниже из корня проекта. Используйте новый номер версии для каждого выпуска.

```bash
git tag v0.1.2
git push origin v0.1.2
```

4. Откройте [Actions](https://github.com/EvilToasterDBU/sevenzip-fm/actions). В Linux packages дождитесь обеих сборок Flatpak и остальных пакетов. Publish signed packages запустится после успешной сборки тега. Он подпишет репозиторий, проверит установку, загрузит файлы релиза и обновит GitHub Pages. Ключ подписи хранится в секрете PACKAGE_SIGNING_KEY.
5. Зафиксируйте адрес и хеш нового архива исходников для локальных сборок. Замените номер в команде на выпущенную версию.

```bash
GITHUB_REF_NAME=v0.1.2 bash packaging/dist/tag-sources.sh
(cd packaging/aur && makepkg --printsrcinfo > .SRCINFO)
git diff -- packaging/aur packaging/flatpak
```

6. Сохраните изменения в Git. Проверьте обновление из предыдущей версии командами из раздела 1. Проверьте номер в «Справка → О программе» (F1). Отдельно проверьте установку с нуля в чистой учётной записи.

## 3. Как подать приложение в каталог Flathub

Актуальные источники — [требования](https://docs.flathub.org/docs/for-app-authors/requirements), [порядок подачи](https://docs.flathub.org/docs/for-app-authors/submission) и [форма заявки](https://github.com/flathub/flathub/blob/master/.github/pull_request_template.md).

1. Проверьте историю развития и использования приложения. Для нового проекта соберите подтверждения реального использования, обратную связь и историю сопровождения. Flathub может отклонить слишком молодой проект.
2. Ознакомьтесь с [правилами генеративного ИИ](https://docs.flathub.org/docs/for-app-authors/requirements#generative-ai-policy). Для Flathub требуется самостоятельно написанный человеком манифест без помощи ИИ. Текущий YAML для собственного репозитория создан с помощью ИИ и под это условие не подходит. Самостоятельно укажите, какие части приложения, документации и упаковки созданы с ИИ и в каком объёме. Автор сам оформляет коммит заявки, PR и общение с проверяющими.
3. Проверьте доступность идентификатора на Flathub и соответствие имени вашей учётной записи GitHub. Проверьте метаданные AppStream, права на значки и скриншоты, лицензию 7-Zip, файлы desktop и необходимость каждого разрешения. Оцените доступ к домашнему каталогу и съёмным носителям.
4. Создайте на GitHub форк [flathub/flathub](https://github.com/flathub/flathub/fork). Снимите флажок копирования только основной ветки. Склонируйте ветку new-pr и создайте рабочую ветку.

```bash
git clone --branch new-pr https://github.com/EvilToasterDBU/flathub.git
cd flathub
git switch -c sevenzip-fm-submission
```

5. Поместите в рабочий каталог подготовленный вручную манифест и нужные ему файлы. Установите Builder и соберите пакет. Лучше использовать отдельную тестовую учётную запись, чтобы локальная установка с тем же ID не заменила рабочую.

```bash
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.flatpak.Builder
app=io.github.EvilToasterDBU.SevenZipFM
manifest="$app.yml"
flatpak run --command=flathub-build org.flatpak.Builder --install "$manifest"
flatpak run "$app"
flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest "$manifest"
flatpak run --command=flatpak-builder-lint org.flatpak.Builder repo repo
```

6. Исправьте ошибки проверки. Запишите видео работы Flatpak на Linux для заявки. Выберите для коммита только файлы упаковки. Проверьте `git diff --cached`, самостоятельно создайте коммит и отправьте ветку в свой форк.
7. Через сайт GitHub откройте Pull Request в `flathub/flathub`, базовая ветка `new-pr`. Следуйте актуальному шаблону, приложите видео, опишите разрешения и раскройте использование ИИ. Отвечайте на замечания и добавляйте исправления в ту же ветку.
8. После одобрения следуйте приглашению сопровождающих. Проверьте официальную сборку и установку из источника `flathub` в чистой учётной записи. Следующие версии публикуются через отдельный репозиторий приложения на Flathub.
