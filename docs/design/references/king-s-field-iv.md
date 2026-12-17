# King's Field IV: what is known

What was found out about the original game, so that the design takes its feel from it and copies nothing of its content (`docs/decisions.md` D4). Gathered on 2026-12-16 by reading the web pages under Sources, and on 2026-12-17 from the manual; the pictures the user supplied are described in `target-look.md`. Each fact has one of three marks:

- **Confirmed**: read on the fan wiki cleanhit.wiki by one agent and checked by a second reading of the same page, or read in the official manual, which a page number marks, as "manual p. 26".
- **Reported**: one source says it (a review, a Japanese preview, a fan page) and it was not checked.
- **Unknown**: no source found, or the sources disagree.

`docs/design/gameplay.md` says which facts the game uses. A fact here is a source of ideas for the feel, not a rule to follow: the game reuses no name, creature, item, map, text or picture of the original, and designs its own level, characters, screens and menus.

## The HUD (confirmed)

| Element | Shows | Fills |
| --- | --- | --- |
| Orb | health | from the bottom up |
| Arc around the orb | magic points | from the lower right, around, to the upper right |
| Red bar, "Stamina" | the physical gauge | from the left |
| Blue bar, "Action" | the magic gauge | from the left |
| Small bar, "Breath" | air under water only; with none left, health drains fast | from the left |

The manual (p. 10) numbers them 1 to 5 in this order and calls them the HP, MP, Physical, Magical and Air gauges. An empty HP gauge ends the adventure and an empty MP gauge stops magic; the Air gauge depletes slowly under water, and once it is empty the HP gauge falls fast.

Reported: no numbers are shown; a Japanese blog calls the two bars the power and magic gauges; a clock shows at save points. Unknown: whether the orb darkens or glows with a status, and any enemy health bar, compass or item name on screen.

## Fighting

Confirmed:

- A weapon has a startup, an active part and a stamina recovery delay. The wiki lists them in frames of a 60 a second display (the game runs at 30 inside): the Wooden Club has 34, 8 and 30; across 57 weapons the startup runs from 26 to 62, the active part from 4 to 22 and the delay from 0 to 100. No time for the swing's return after the active part was found.
- A swing with too little stamina is a "glancing blow": the weapon clinks off.
- The physical gauge (the red bar) sets a swing's strength: with it full the weapon does its maximum damage on a hit; with it half full the damage is 50 % less (manual p. 10). For the most powerful swing, wait until the red Power bar is full before swinging again; after running, the fatigue leaves the power at zero for a moment before it builds back up, and while the bar is at zero a swing does no damage (manual p. 26).
- Magic can be cast only when the magical gauge is full (manual p. 10 and 26).
- The manual's battle technique, "Slash & Move" (p. 27): with the Power gauge full, move in, hit with the sword and move back; an enemy freezes for a brief moment when it attacks, which is the time to move back; L1 and R1 (strafe) let you charge an enemy from the side or the back, "in order to assure no damage"; never let the enemy surround you. Weapons differ in power, reach and speed: some are longer, some heavier and slower to swing.

Reported:

- Nothing is held to charge a swing. Heavier weapons recharge slower. Running drains the magical gauge as well as the physical one.
- Nine damage types: Slash, Hit (blunt), Stab, and six elements (Fire, Earth, Wind, Water, Light, Dark). A weapon's values plus the Physical stat set the damage; head, body, gloves, boots and shield resist each type. A skeleton (110 health) is weak to Hit and resists Stab; spiders and the walking dead are weak to Fire; slimes resist Slash.
- Durability falls with use and cuts power and defence; gear can break and a smith repairs it.
- Heavy armour stops the player running (Game Watch; another review says it stops walking). The equipment screen's "4.4 / 20.9" is probably the worn weight over the limit, since the wiki gives the Wooden Club a weight of 4.4 (inferred; the club worn in the user's picture `07` is named Timber Club, which may be the same item under another name, unchecked); the limit follows the Physical stat and level.
- Sword magic needs weapon level 3 and both gauges full.

Unknown: a choice between thrust, slash and chop (weapons carry fixed Slash, Hit and Stab values); knockback and staggering; hit locations; the damage monsters deal (only health is listed, for example 20 for a Crow, 91 for a Maneater).

## Stats, items and saving (reported, except where marked)

- Health, magic, Physical and Magical stats rise with levels; weapon levels rise with use (level 2 at 180 weapon experience, level 3 at 480; spells at 50 and 150). Health and magic never regenerate. Level 1 may have 50 health and 0 magic (a garbled fan page). Confirmed (manual p. 28): defeating an enemy gives experience points and, when there are enough, a level that raises HP and MP; fighting with a weapon raises the Physical power and fighting with magic the Magic power; a weapon's and a spell's level rise with use and stop at 3.
- The player starts with nothing. A Herb (30 gold) heals a little, a Mushroom restores magic, an Antidote (90 gold) cures poison, other roots cure everything but poison. Ailments: poison, darkness, curse, silence, paralysis, drowning. Confirmed (manual p. 28): Poison drains hit points for a time, Paralyze stops movement for a time, Dark makes it hard to see, Curse weakens Physical and Magical power with the hit points and magic points, Lethargy slows movement and Silence seals magic; only one of them can be cured by the antidote plant (the wiki says poison), and the others need magic, a crystal or a special plant, or run their course (the text says five conditions and lists six).
- Confirmed (manual p. 21): an item lying on the ground is taken by standing in front of it and pressing the action button, which shows it at the centre of the screen, where the same button takes it and Circle leaves it; the same button starts a conversation with the character next to you, and what each said is kept in a journal. Reported: the menu pauses the game; one button is an item hotkey.
- Statues save (how far apart is disputed); springs heal; death returns to the last save. A trap kills within two steps of the start.

## The start of the game

Reported: the first person you meet gives you a club ("You don't look very well equipped. Here, take this."). The user's pictures show it leaning on the cliff in the open ravine, taken with the action key, floating to the middle of the screen and turning. A fan blog lists what follows: a save statue ahead, collapsing ground, a dead spring, a first enemy (a pill bug), a ruined settlement, a shop, a valley and a mine.

## Enemies, levels, controls and sound (reported, except where marked)

- Enemies attack without warning, even from behind, and groups of skeletons appear when a room is entered (Game Watch); a guide says most telegraph their attacks. Circling an enemy works (Retroware); Hardcore Gaming 101 disagrees. Skeletons shoot arrows, zombies spit poison, slimes poison what is near.
- Dungeons are lit only 10 to 15 m ahead and are very dark even at full screen brightness. A wrong path or a fall can kill; inscriptions give hints; there are five maps, guide stones that teleport, a hub tower with shortcuts, shops and springs, hidden doors, and planks that sink over poison. Most of the game is underground.
- First person only. Confirmed (manual p. 3): the directional buttons move forward and back and rotate left and right, the left analog stick moves the character, L1 and R1 strafe, L2 and R2 look up and down (together they reset the view to straight ahead), X is the action button and also runs, Square attacks, Triangle casts magic, Circle opens the menu and cancels, Select is a shortcut and Start pauses; the assignments can be changed under KEY CONFIG. The list has no jump, crouch or block button. Reported: the Japanese version has triangle for the sword and square for magic; a full turn takes about 10 seconds.
- The score is orchestral and synthesiser, subdued; it plays throughout (Digitally Downloaded) or in short loops (Retroware). Footsteps, monsters and arrows are positional; hits sound weighty. Unknown: the wind.

## Other places (eyeballed, not copied)

Ten press screenshots (Game Watch, IGDB, Kotaku, Retro-Replay, a Blogspot page, a Polish gallery) were looked at for places the user's pictures do not show. None is saved in the repository, and the colours are estimates, not measurements.

- **Palette**: desaturated earth tones (olive, khaki, ochre, umber) with a tint per area: grey ruins, verdigris catacombs (`#3c5b54`), blue-grey ice caves (`#3f5564`), yellow-brown dungeons. Saturated colour is rare and means something: orange flame, cyan magic, acid-green poison, the red orb.
- **Light**: torch pools fall to pure black. Flames are billboard sprites with a soft halo and a warm radial pool; shadows are baked or projected silhouettes; spells are additive white, cyan or orange blooms.
- **Fog**: indoors it is black, so the draw distance hides in the dark (10 to 15 m legible). A paler misty forest has `#d5e0ea` mist, ochre ground, white motes and huge trunks that dissolve at about 30 to 50 m (a guess).
- **Textures**: soft, painterly and low in resolution, smeared on slopes, with baked dirt and shade and visible repetition.
- **HUD**: in every shot, with no numbers.

These notes serve the interiors left to B2 in `docs/backlog.md`; M1 has none.

## Sources

- The official manual of the US release for the PlayStation 2, <http://www.atensionspan.com/KML/PS2/King's%20Field-%20The%20Ancient%20City%20(USA).pdf>, supplied by the user. It is 36 pages of scanned pictures with no text layer, so the pages were rendered and read by eye; the facts above come from its pages 3, 10, 21 and 26 to 28, by the manual's own page numbers.
- The fan wiki, <https://www.cleanhit.wiki/KF4:UI>, `KF4:FAQ`, `KF4:Stats`, `KF4:Frame_Data`, `KF4:Creatures`, `KF4:Weapons`, `KF4:Items` and `KF4:NPCs` on the same site.
- Reviews and articles: RPGFan, <https://www.rpgfan.com/review/kings-field-the-ancient-city/> and `-2/`; Hardcore Gaming 101, <https://www.hardcoregaming101.net/kings-field-iv-the-ancient-city/>; Kotaku, <https://kotaku.com/kings-field-4-kill-you-like-it-2000722569>; Retroware, <https://articles.retroware.com/2021/11/04/revisiting-kings-field-iv/> and <https://articles.retroware.com/2020/10/27/dungeon-crawling-in-kings-field-the-ancient-city/>; Digitally Downloaded, <https://www.digitallydownloaded.net/?p=45847>; LaptopMag, <https://laptopmag.com/gaming/if-you-loved-elden-ring-you-have-to-play-kings-field-iv>.
- In Japanese: the Game Watch preview of 2001-10-30, <https://game.watch.impress.co.jp/docs/20011030/kfiv.htm>; a fan blog, <https://otomemory.blog.jp/archives/1053291571.html>; one fan page whose text was garbled.
- Not readable by the tools (search excerpts only): GameFAQs, GameSpot, RPGamer, Neoseeker, Fandom, and a scan of the Prima guide.
