# 中英日名词对照表 · Name glossary · 名称対照表

《仁王3》里武技、技能、忍术、阴阳术、武器、防具、饰品、道具、书籍、妖怪、人物、守护灵、魂核、词条、地点、任务和称号的中文、英文、日文名称。全部取自 PC 3.1.1.0 的游戏文字，不是自行翻译。

Chinese, English and Japanese names from the game's own text on PC 3.1.1.0. Use it to translate a name between the three languages.

PC 3.1.1.0 のゲーム内テキストから取り出した、中国語・英語・日本語の名称対照表です。

## 去哪里查 · Where to look

| 页面 Page | 内容 Contents |
| --- | --- |
| [martial-arts.md](martial-arts.md) | 武技，按武器分类 · Martial arts by weapon |
| [skills.md](skills.md) | 武士与忍者技能、忍术、阴阳术、使役符、守护灵技、妖怪招式 · Skills, Ninjutsu, Onmyo Magic, Summoning Seals, Guardian Spirit Skills, yokai attacks |
| [weapons.md](weapons.md) | 武器 · Weapons |
| [armor-and-accessories.md](armor-and-accessories.md) | 防具与饰品 · Armor and accessories |
| [items-and-books.md](items-and-books.md) | 道具、材料、武技书、技能书、锻造书、文献 · Items, materials, books and documents |
| [yokai-and-characters.md](yokai-and-characters.md) | 妖怪、人物、守护灵、魂核 · Yokai, characters, Guardian Spirits, Soul Cores |
| [effects.md](effects.md) | 词条、恩宠、套装效果、状态 · Special effects, Graces, set effects, status effects |
| [places-and-missions.md](places-and-missions.md) | 地点与任务 · Places and missions |
| [titles.md](titles.md) | 称号 · Titles |
| [other-terms.md](other-terms.md) | 其他用语 · Interface labels and every other short term |
| [names.csv](names.csv) | 以上全部，一张表 · All of the above in one table |

## 查找方法 · How to search

- **英文名先忽略大小写、空格和连字符。** 玩家常把一个词拆开写。例如 “kick slash”“kick-slash” 都是 **Kickslash**，即忍刀武技 **扫踢**（日文 薙ぎ蹴り）。能拆开的名称在括号里附了拆开的写法。
- **Ignore case, spaces and hyphens in English names.** “Kick slash” is **Kickslash**, the Ninja Sword martial art **扫踢** / 薙ぎ蹴り. Split spellings are in parentheses. They are search aids, not game text.
- 同一个名称可能属于几种武器，请看“类别”。一个英文名也可能对应不同的中文名。 · A name can belong to several weapons, and one English name can have several Chinese names. Check the category.
- 武技的“贰”“叁”等级没有单独列出。“…”代表游戏会填入的内容。 · Higher ranks (II, III) are omitted. “…” marks text the game fills in.
- **列在这里不代表能在游戏里拿到。** 例如“轻业法”和“冬月明澄法”有名称，但目前没查到来源。 · **A listed name is not proof that it can be obtained.** Acrobatics (轻业法) and Rising Frost Moon (冬月明澄法) have names but no known source.

## 更新 · Updating

These pages are generated. Do not edit the tables by hand. The script accepts only the PC 3.1.1.0 executable and reads the game folder without changing it.

```powershell
node tools/export_name_glossary.mjs "<Nioh 3 folder>"
```
