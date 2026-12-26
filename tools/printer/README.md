# printer

Единый инструмент для подготовки книг к печати (замена старым `b2pdf.sh`,
`booker.sh`, `epub_to_booklet.sh`, `convert_epub_to_booklet.sh`, `mabo.sh`).

## Команды

```bash
# Установить зависимости (pacman/apt)
printer install

# Электронная книга / PDF / DJVU -> аккуратный A5 PDF + тетради <имя>_PRINT.pdf
printer a5 book.epub
printer a5 book.fb2 -o my_book_A5.pdf
printer a5 scanned.pdf
printer a5 book.epub --no-booklet

# Книга/буклет через pandoc -> typst -> pdfbook2/pdfjam
printer booklet ./articles-dir "Название сборника"
printer booklet article.md
printer booklet book.epub
printer booklet book.fb2 -t "Моя книга" -o book_print.pdf
printer booklet book.epub --signature 16
```

## Что объединено

- `a5` — логика `b2pdf.sh`: `pandoc + xelatex` для epub/fb2/mobi/azw3 с полями под
  сшивку, `pdfjam`/`ddjvu` для pdf/djvu, затем `pdfbook2`/`pdfjam` для тетрадей.
- `booklet` — логика `booker.sh`/`mabo.sh`/`epub_to_booklet.sh`/`convert_epub_to_booklet.sh`:
  папка Markdown-статей или один файл md/epub/fb2, Lua-фильтр для EPUB/FB2,
  Typst-шаблон, затем `pdfbook2`/`pdfjam`.
- `install` — набор зависимостей из старого `b2pdf.sh -i` + `typst`, `poppler` и
  пакеты для `pdfbook2`/`pdfjam`.

Шаблоны Typst и Lua-фильтр лежат в `assets/` и вшиваются в бинарь через `include_str!`.

## HP LaserJet P2055dn

Инструкция по настройке CUPS/PCL3 перенесена в [`HP_P2055dn.md`](HP_P2055dn.md).
