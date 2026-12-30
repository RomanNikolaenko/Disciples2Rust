# Game design decisions

Decided by the project owner on 2026-12-14 (StepTree, group 2 "Рішення перед стартом").
They set what the next features build toward. Every number here is a starting value to
tune, and the names are working names that may change. Points marked *default* were
not asked about: they are small reversible choices to confirm when the feature lands.

The factions are this game's own. They are not the races of Disciples II, and no art,
name or text is copied from that game; only the title on the main menu names it, "Disciples
II: Reborn", by the owner's wish and after their sketch (2026-12-30). Its letters are drawn
for this game (`tools/ui/title.py`).

## Data files

Asked for by the project owner on 2026-12-28: what the game is made of stands in files, not
in the code, **one file a type of thing**, so that it is easy to find and change:

| File in `assets/data` | What it holds |
| --- | --- |
| `items.toml` | what heroes wear, potions and scrolls |
| `spells.toml` | the spell book and the neutral spells |
| `skills.toml` | the skills heroes learn, and what the computer takes first |
| `units.toml` | heroes, fighters, creatures, and which of them the capital hires |
| `buildings.toml` | the capital's buildings |
| `lands.toml` | the kinds of ground: their look, what stands or lies on them by itself, their weather |
| `props.toml` | the 3D models that can stand on a map: plants, stones, bones |

- The top of each file tells what every line means. An entry has its key (for maps and
  saves), its English and Ukrainian name, and its numbers; what it *does* is picked by name
  from the effects the code knows. So a new item or spell needs no code, a new kind of
  effect does. No script language: nothing here needs one yet.
- The files are read as the game starts, so a change shows after a restart, without
  building the game again.
- *Default:* if a file is missing or has a mistake, the game plays with the copy it was
  built with, all seven files of it, and the main menu tells which file and line to look at.
- *Default:* a file may hold as much as the windows have room for: 5 spells of a level, 3
  buildings side by side in 2 rows, 3 fighters and 3 heroes for hire. No two potions or
  scrolls may do exactly the same.
- Skills that do the same add up, as worn items do.
- The tests of the rules play with files of their own (`tests/data`), so numbers may
  change freely.

## Maps

Asked for by the project owner on 2026-12-28: get everything ready so that later there can
be **a map generator and a way to make maps oneself**, with all the models at hand and the
ground changed piece by piece where wanted. Neither the generator nor the editor is made
yet; what they will write and read is:

- **A map is one file**, `assets/maps/<name>/map.toml` (`src/game/world/map_file.rs`). It says
  only what makes the map differ from others: the terrain and **the land of every tile, a
  letter each**, tiles kept bare, props placed by hand, hills, figures and places, and a
  `seed`. No picture has to be painted for it.
- **What maps are made of is shared by all of them**: the lands and the models are data
  (`lands.toml`, `props.toml`), not a part of a map. A new model or a new kind of ground is
  there for every map at once.
- **A piece of ground changes by its letters**: the borders, the plants and the stones follow.
- *Default:* **what a tile looks like depends on nothing but the tile, its land and the
  seed**. Changing one piece, adding a model to the data or making the map larger leaves
  everything else where it was, so a map made by hand does not shuffle under its maker.
- *Default:* a prop placed by hand is dressed as the land under it: `rock_1` is mossy on the
  green land, bare on the snow, and changes with the land. Named with a look
  (`bare_rock_1`), it keeps it anywhere.
- *Default:* a map with a mistake does not open; the log says what is wrong and where.
- Still to come, each a step of its own: a screen where one paints the lands and stands the
  props; writing the map file from it; a folder for the player's own maps and choosing one in
  "New game"; the generator, which fills in the same file.

## Units

**The first units are out of the game and the map is cleared** (the project owner,
2026-12-27): new ones come in their place. Until then:

- **Three kinds are back** (the project owner, 2026-12-29), the owner's own models; their
  numbers in `assets/data/units.toml` are *defaults*. None has a clip for its death, so they
  crumble away (see "Death" under "The battle's and the hero's windows"):
  - the **Archlich** (Архіліч), a hero that strikes in melee: 140 health, 24–34 damage,
    initiative 50;
  - the **Abyssal Harvester** (Жнець безодні), a fighter with a scythe, in melee too: 110
    health, 28–38 damage, initiative 60, for hire at 120 gold;
  - the **Dracolich** (Драколіч), a large creature whose breath reaches the whole enemy
    squad: 260 health, 20–30 damage, initiative 35, for hire at 300 gold;
  - five **spies** (2026-12-30), alike but for their looks: see "Spies".
- The first units' models are deleted, with every other one but the ground's plants
  (2026-12-28). There is no building that opens a branch.
- `maps/plain` is its ground, flat (see The ground), and on it two archliches in the middle
  of the map, the player's with a dracolich and a neutral one with a harvester to fight,
  and the player's five spies in a row beside the first (*default*): no capital, mines,
  cities or any other place, and no bush. Nor is there a rival, so nothing wins it.
- *Default:* the rules below stay in the code and wait for the new units. Where they name
  a Paladin, an Aegis Knight, the Ironbound Warlord and the others, or say what stands on
  `maps/plain`, they tell of the first units and the map as it was. The tests still play
  with both (`tests/data/units.toml`, `tests/data/plain_places.toml`).
- *Default:* a map with nobody on it has no fog of war, so that it can be looked over.
- Saves from before have nobody left to play with.

## Factions

Two factions to start with; more come later, one at a time, each with its own land.

| Faction | Side | Land on `maps/plain` | Style | Hero (the first units) | Fighters (the first units) |
| --- | --- | --- | --- | --- | --- |
| Order of Dawn (Орден Світанку) | the player | 1, the green land | knights | Paladin | Aegis Knight, Gilded Aegis |
| Ash Forge (Кузня Попелу) | the rival | 2, the burning land | fire smiths and iron or stone constructs, not demons | Ironbound Warlord | Crimson Harbinger, Stonebound Sentinel |

Neutral among the first units: Underdark Blade Dancer and the dragon. The dead, snow, moss and autumn lands
have no faction yet.

## Resources

- **Gold** pays for hiring and buildings.
- **Mana**, one kind per faction (as many kinds as factions), comes from mana sources
  on the map and pays for spells. Named by the project owner on 2026-12-15 (StepTree
  step 6.1): **Dawn mana** (Мана Світанку) for the Order of Dawn and **Ash mana** (Мана
  Попелу) for the Ash Forge.

### Income (2026-12-15, step 6.1)

The project owner decided that, until mines and mana sources come (step 6.2), a capital
brings gold and its faction's mana each turn. *Default* numbers and rules, to confirm or
change (`src/game/world/economy.rs`):

- The capital pays **100 gold and 10 of its faction's mana** as each of its side's turns
  begins: the player's first income comes on day 2.
- A new game starts with an empty treasury (the scenario format, step 10.1, may set
  another).
- The map's top right shows the gold and each kind of mana the player has or gains,
  with what comes in each turn: "Золото: 200 (+100)".
- Victories still bring the beaten side's gold (see "Experience and trophies").
- Resource markets on the map trade gold for mana and mana for gold (see "Resource
  markets", step 8.5).
- Saves (format 6) keep the mana by kind; an older save has none.

### Mines and mana sources (2026-12-15, step 6.2)

*Default* rules and numbers, to confirm or change (`src/game/world/economy.rs`, the
`[[sites]]` of `assets/maps/plain/map.toml`):

- A **gold mine** brings its holder **50 gold** a turn, a **mana source** **10 mana** of
  its kind (a Dawn or an Ash source), paid with the capital's income as each of the
  holder's turns begins.
- They start as nobody's. A hero takes one by stepping on it, walking through or
  stopping; it stays its side's until someone takes it back. The rival's heroes take
  them the same way (see "Rival", step 9.1).
- `maps/plain` has four: a gold mine north-east of the capital, a Dawn source
  south-west of it, a gold mine under the Blade Dancer in the west (beat it to reach
  the mine) and an Ash source in the burning land.
- Until they have models, each shows as a plate with its name under its tile, edged in
  gold when the player holds it, red when the rival does, gray when nobody does; the
  fog of war hides it until seen. Hovering the tile names it.
- Saves (format 7) keep who holds each; an older save has them all nobody's.

## Squad

- A 2×3 grid: a front row of three cells and a back row of three. The front row fights
  hand to hand; the back row shoots or supports.
- Large creatures take both cells of a column, front and back.
- **Leadership** is how many fighters a hero leads, the hero included. It starts at 3
  and grows with the hero's levels up to 6. *Default:* a large creature counts 2.

## Battle

Asked for by the project owner on 2026-12-29: **the battle's rules follow
[Gallean](https://gallean.org)'s**, rewritten in Rust (see `licenses/GALLEAN.md`). They took the
place of the first, simpler ones. The rules are in `src/game/world/battle.rs` and
`src/game/world/battle/`; the numbers of each unit in `assets/data/units.toml`, so that they can
be tuned without code changes.

- **Rounds.** Everyone on the field acts once a round, the highest initiative first, with 0 to 9
  added by luck, drawn anew every round.
- **Waiting.** Once a round, while someone else is still to act: those who waited act after
  everyone, in the order they waited.
- **Whom an attack reaches:**
  - melee: from its side's nearest line (the back one only once the front one is empty) to the
    enemy's nearest line, **its own row and those beside it**; anyone of that line when nobody
    stands there;
  - ranged: any enemy;
  - magic: the whole enemy squad.
- **Hit or miss.** Each unit has an accuracy. A blow lands when the mean of two draws of 0 to 99 is
  no higher, so 85 is 96 blows in 100, 80 is 93 and 50 is 52; the hero's window shows that chance,
  not the number. Each target of a whole-squad blow is hit or missed on its own, and a **hero** that
  strikes a whole squad is 10 less accurate against each further one.
- **Armor** takes its share off a blow, 90 percent at the most. **Defending** takes off half of
  what armor lets through, until the fighter's next turn. A blow that lands does at least 1.
- **Retreat is each fighter's own**, as in Gallean. One that retreats turns its back on the enemy
  at once and ends its turn; it leaves the field, alive, when its next turn comes (a turn later if
  it had waited in this round), and until then it can be struck. It is not asked again. Nobody can leave walls they guard (a city, the capital, ruins), and neutrals only when
  they are scared off.
- **The end.** A side with no one left on the field has lost. The winners' healers then have one
  more turn each if someone is wounded ("defend" skips it), and poison is gone.
- **After it** a beaten squad that got away keeps those who left and **steps one tile back** on the
  map, straight away from the winner or as near to that as it can; it stays where it is in a city or
  with nowhere to go.

### What units may do

All of it is there for new units to use (the commented example in `assets/data/units.toml` tells how);
the units there are have none of it yet but accuracy: the archlich 85, the harvester and the spies 80,
the dracolich 75 (*default*).

| | What it does |
| --- | --- |
| strikes twice | a second turn right after a strike, to strike or defend only |
| drains | a share of the health its blows take is its own; what it has no need for may go to the wounded of its side |
| armor | a percent off every blow |
| source | what its blows are made of: weapon, mind, life, death, fire, water, earth, air |
| wards | a source or an affliction that never harms it, or not the first time in a battle |
| poison, frostbite, blisters | health lost as each of the next turns begins; the three add up, and of one kind the stronger stays |
| paralysis, petrifying | the next turns are lost; one held already is not held longer |
| fear | the struck one retreats; it loses a turn instead where nobody can leave |
| weaken, slow, shatter | weaker blows for some turns, less initiative for some rounds, less armor to the end |
| heal one or all, cure, revive | health back; rid of what eats and holds; a fallen one back up once a battle |
| war cry, urge, protect | the squad strikes harder for some turns; another one acts at once; a ward until the giver's next turn |

- An affliction goes with a blow that hit, has a chance and wards of its own, and does not take hold of
  one that fell. A unit without damage strikes with it alone. How long it lasts may be drawn from a
  range.
- Unlike Gallean's, a unit here may both strike and help, as it chooses each turn.
- Levels add to health, damage, worth, healing and what poison takes (+10% a level), not to the rest.
- **Left out**, as no unit needs it: summoning, turning into others, draining levels, critical blows,
  and the bonuses of a chosen difficulty.

### What a fighter does on its own

The enemy always, the player's in an auto-battle, both where nobody watches. Everything it could do gets
a score, and it does what scores highest:

- to strike: best whom the blow is sure to fell, or who heals; then whoever has the least health left, armor
  counted; hardly ever one that defends or has a ward to spend, never one that is immune;
- to help: at once if the unit does nothing else; one that strikes too heals only those down to half their
  health, and strikes rather if that fells;
- to wait: when its next blow would fell the target and this one does not, or a healer when the enemy is
  about to wound someone, and only if it lives through the round;
- a **leader leaves** when the enemy has more than three quarters of the strength on the field, someone stays
  to cover it and it can still get away (the player's in an auto-battle too); neutrals never do;
- an enemy hero's supplies: see "Potions and scrolls". Else it defends.

In a battle nobody watches the attackers retreat after 40 rounds, and after 70 it is nobody's.

### Battle defaults

- A unit that falls leaves its squad after the battle. A leader that falls while someone of its squad
  lives gets back up with 1 health; a squad that falls whole is gone from the map.
- Wounds stay after a battle; the capital, cities, potions and spells heal them.
- In battle the player clicks an enemy to attack, or one of their own (lit green) to help: on the field or on
  its card. "Miss" (Промах) and "No effect" (Не діє, a ward held) rise over a fighter's head as damage does;
  its card tags what lasts on it and that it retreats. One that leaves is gone from the field when its turn
  to leave comes, several one after another, and its card goes gray.
- Effects end with the battle.

## Experience and trophies

Decided by the project owner on 2026-12-14 (StepTree steps 4.3 and 5.7):

- A full experience bar makes a fighter the **next kind of its branch**; a kind at the
  end of its branch gains a **level** instead. For now the only branch is Aegis Knight →
  Gilded Aegis (the Gilded Aegis became stronger for it); the other branches come with
  new kinds and art. Since step 6.4 the player's fighters take a branch only once the
  capital's building that opens it stands (see "Capital buildings").
- The winner takes **gold** for the fallen enemies; a gold counter shows on the map.
  Since step 7.1 the winner's hero also takes the **items** of a leader whose whole
  squad fell (see "Items").
- Since step 8.4 a training camp also sells experience for gold, to the hero and the
  fighters it leads (see "Training camps").

*Default* rules and numbers, to confirm or change:

- Since 2026-12-29 as in Gallean: the worth of each one that falls is shared equally (rounded
  down) by the foes on the field **at that moment**; whoever lives through the battle gets at
  least 1, the fallen nothing (a leader that gets back up too). Both sides gain, the beaten who got
  away as well. **One that left the field learns but does not grow by it**: its bar stops one short
  of full.
- Gold comes from a victory only: the player takes the gold of the enemies that fell, not of those
  that got away. A leader that got away keeps its items. The rival's
  treasury (step 9.1) gets none from battles yet. The player starts with 0 gold.
- A bar holds the kind's experience at the first level and half as much again with
  every level after (100, 150, 200...). Experience left over counts towards the next
  bar; a new kind starts again at level 1.
- Each level above the first adds 10% of the kind's health, damage and worth.
- Growing (a level or a new kind) heals the fighter whole.
- A hero never changes kind: it only gains levels, and each one adds 1 to its
  leadership, up to 6, and lets it learn a skill (see "Hero skills").

| Kind | Experience bar | Worth | Gold |
| --- | --- | --- | --- |
| Paladin, Ironbound Warlord (heroes) | 150 | 60 | 60 |
| Aegis Knight, Knight | 100 | 35 | 30 |
| Gilded Aegis (125 health, 22–32 damage, initiative 50) | 160 | 55 | 50 |
| Stonebound Sentinel, Crimson Harbinger | 120 | 45 | 40 |
| Underdark Blade Dancer | 120 | 45 | 50 |
| Dragon | 300 | 150 | 200 |

## Hero skills

Decided by the project owner on 2026-12-15 (StepTree step 4.4): each level a hero gains
lets it learn **one of three skills offered at random** from those it has not learned;
a skill is learned once, and an AI hero picks on its own. The first set has skills of
four kinds: the hero's own strength, its squad in battle, the map, experience and gold.
Leadership still grows by 1 a level as before.

*Default* skills and numbers, to confirm or change (`assets/data/skills.toml`):

| Skill | Kind | What it does |
| --- | --- | --- |
| Toughness (Витривалість) | the hero | its health +15% |
| Might (Міць) | the hero | its blows and healing +15% |
| Swiftness (Стрімкість) | the squad in battle | everyone's initiative +10% |
| Shield Wall (Стіна щитів) | the squad in battle | everyone takes 10% less damage from blows |
| Pathfinder (Слідопит) | the map | +2 steps of movement each turn (26 points instead of 22) |
| Respite (Перепочинок) | the map | the hero and its squad regain 10% of their whole health as each of its side's turns begins |
| Mentor (Наставник) | experience and gold | the squad's fighters gain 20% more experience |
| Plunder (Здобич) | experience and gold | victories bring 25% more gold |

- The player chooses on the map once back from the battle, in a window with the three
  skills as cards; there is no putting it off (Esc still opens the exit dialog). Two
  levels at once give two choices one after the other. With fewer than three skills
  left, fewer are offered; with none left, a level brings no choice.
- The AI hero takes the first of its offer in this order: Toughness, Might, Shield
  Wall, Swiftness, Mentor, Respite, Pathfinder, Plunder (it does not walk the map yet).
- Toughness adds its health at once. Shield Wall is armor: a defence takes off half of what
  it lets through, and it does not touch poison. Experience and gold bonuses are rounded down.
- The hero's window lists its skills on the parchment; beside a garrison the squad screen lists
  them under the leadership.
- Saves keep the skills and the choices still owed; a hero from an older save owes a
  choice for each level above the first.

## Capital and garrison

Decided by the project owner on 2026-12-15 (StepTree step 4.5): the player's capital
comes now, in its smallest form, so that fighters can be swapped between a squad and a
city. Its look and hiring wait for group 6 (its buildings came with step 6.4, see
"Capital buildings"); the rival's capital comes with the scenario.

- The capital stands on one tile of the middle land (`assets/maps/plain/map.toml`,
  `[capital]`) and keeps a **garrison**: a 2×3 grid like a squad's, with nobody leading
  it, so only its places limit it.
- When the player's hero ends a walk on the capital's tile, the capital's screen opens:
  the garrison on the left, the hero's squad on the right. While the hero stands there,
  "Squad" opens the same screen.
- A fighter moves the way it moves within a squad: it is dragged to a place in either
  grid; whoever stands there takes its old place.

*Default* rules, to confirm or change (`src/game/world/squad.rs`, `transfer`):

- The hero never leaves its squad, and no fighter of the garrison takes the hero's
  place.
- The squad may not end up needing more leadership than its hero has; a trade that
  keeps the count is allowed with a full squad. A refused move says why under the grids.
- With a large creature on either side, the two lanes trade whole, each fighter keeping
  its line; a lane with the hero in it cannot trade.
- The garrison starts with two Aegis Knights in the front row (top and bottom).
- Fighters in the garrison keep their health and experience. Since step 6.3 they heal
  as a city of the highest level does (50% a turn), and so does a hero standing there,
  with its squad (see "Cities").
- Until it has a model, the capital shows as a plate with its name under its tile, and
  hovering the tile names it.
- Saves (format 5) keep the capital's tile and garrison; an older save gets the map's
  capital with its starting garrison.

## Capital buildings

Decided by the project owner on 2026-12-15 (StepTree step 6.4):

- A building **opens a branch**: a fighter of the player's grows into the next kind of
  its branch only once the capital's building for that branch stands. Buildings will
  also add kinds to what the capital hires once new kinds come (see "Hiring").
- **One building a turn**, paid in gold from the treasury; it stands at once.
- Without the building a fighter **waits with a full bar**: its experience stops at the
  full bar (what more it gains is lost) and its level stays. Once the building stands,
  it grows into the next kind after its next battle, even one that brings it nothing.

*Default* rules and numbers, to confirm or change (`assets/data/buildings.toml`):

- The Order of Dawn has two buildings so far: the **Gilded Hall** (Золочена зала),
  **400 gold**, opens Aegis Knight → Gilded Aegis; the **Mage Tower** (Вежа магії),
  **300 gold**, opens the spells of the second level (see "Spells"). A building may need
  another to stand first, which makes the buildings a tree; more come with new kinds.
- Only the player's fighters wait for buildings. The neutral guards and the rival's
  fighters grow freely until the rival has a capital of its own. A branch that no
  building opens never waits, and a hero never changes kind, as before.
- On the capital's screen "Buildings" stands under the garrison (where a city has
  "Upgrade") and "Close" under the squad. It opens a card for each building, a row for
  each step down the tree: its name, the branch or the level of spells it opens, its
  price or why it cannot go up now (built, needs another first, one built this turn
  already, not enough gold), and "Build" under it. "Back" or Esc returns to the
  capital's screen.
- After a victory the summary names a fighter of the player's that waits, and the
  building it waits for.
- Saves (format 9) keep the buildings that stand and whether one went up this turn; an
  older save gets none built.

## Hiring

Decided by the project owner on 2026-12-15 (StepTree step 6.5):

- The capital hires the **first kind of each of its faction's branches and its
  heroes**; the later kinds of a branch come only with experience. Buildings will add
  new fighters to the hiring once new kinds come.
- Hiring and building go on **from the capital at any time**: "Capital" on the map
  opens its screen even with no hero there (the garrison, and an empty hero's card in
  place of a squad). With a hero standing in the capital, fighters may be hired
  straight into its squad.
- A new hero, at the first level and leading nobody, comes out onto the capital's tile
  while **nobody stands there**. The last hero falling is no defeat while the player
  holds the capital.

*Default* rules and numbers, to confirm or change (`src/game/world/hire.rs`, prices in
`assets/data/units.toml`):

- The Order of Dawn hires the **Aegis Knight for 80 gold**, the **Paladin for 200
  gold** and the **Spy of the Order for 150 gold** (see "Spies", step 9.4).
- A click on an empty place of the capital's garrison, or of the squad of the hero
  standing there, opens the hiring window for that place; a click on the empty hero's
  card opens it for a hero. Each kind shows on a card: its portrait, name, health and
  damage, and its price or why it cannot come (not enough gold, the squad's leadership
  or the garrison's places used up, someone standing in the capital); "Hire" under it
  hires, "Back" or Esc returns.
- A fighter comes whole at the first level into the place clicked. Hiring has no limit
  a turn beyond the gold, and a new hero may walk at once.
- "Capital" stands over "Squad" on the map and waits while anyone walks. It opens the
  screen of the hero standing in the capital (selecting it) if one does.
- Defeat comes with no figure of the player's left and no capital, or with the capital
  lost to the rival (see "Rival", step 9.1).
- Saves need nothing new: a hired hero is a figure and hired fighters are units like
  any other.
- Mercenary camps on the map also hire out fighters, into a hero's squad (see
  "Mercenary camps", step 8.3).

## Items

Decided by the project owner on 2026-12-16 (StepTree step 7.1, the hero's inventory
and equipment):

- A hero wears up to **one weapon, one armor and two amulets**; an item works only
  while worn. The rest lies in its **bag, which has no limit**.
- Items come as **trophies from battles**: neutral guards and enemy heroes carry the
  items the map gives them, and the winner takes them. Since step 7.3 bags of goods on
  the map give items too (see "Treasures"), and since step 8.1 merchants sell them (see
  "Merchants").
- The items of a hero whose whole squad fell **go to the winner's hero**.

*Default* rules and numbers, to confirm or change (`assets/data/items.toml`):

- Eight items, one boost each, for the hero alone (the squad's skills stay with
  skills):

  | Item | Slot | Gives |
  | --- | --- | --- |
  | Tempered Sword | weapon | damage and healing +15% |
  | Dawnsteel Blade | weapon | damage and healing +30% |
  | Riveted Hauberk | armor | health +15% |
  | Bastion Plate | armor | armor +15% (blows take 15% less) |
  | Wayfarer's Charm | amulet | movement +4 points (two steps) |
  | Quickening Locket | amulet | initiative +15% |
  | Seal of Command | amulet | leadership +1 |
  | Warding Stone | amulet | armor +10% |

  The same boost from two items adds up. Items add after skills (Toughness, then the
  items' health).
- **All of them are in the hero's window** (the owner, 2026-12-29: "all items must be in the
  inventory, you drag them from it or double-click"): those worn in the round places beside
  the hero, the rest in the bag under it, each with a picture of its own. There is no
  separate equipment screen. An item is **dragged** onto its place or onto the hero to be
  worn and into the bag to be taken off; a **double click** does the same. As one is
  dragged, where it may go lights up; let go elsewhere, it goes back.
- *Defaults:* put on without a place chosen, an item goes to a free place of its slot, else
  to the first, and what was worn there lies where it lay; taken off with a double click it
  goes to the bag's end. Within the bag items are dragged into any order. Two rows of
  thirteen show; a longer bag scrolls with the wheel or by its rail. An item pointed at
  tells its name, what it is and gives, and how it is used. Items change at any time on
  the player's turn, from wherever the hero stands; a double click on the hero in the
  capital's or a city's screen opens its window there.
- A change that would leave the squad needing more leadership than the hero has (the
  Seal of Command off, or swapped out) is refused with the reason.
- Health keeps its share of the whole as items change it (rounded, so putting an item
  on and off again gives back what was), and a standing hero keeps at least 1. A change
  of movement shows from the next turn.
- The winner's hero takes all the fallen leader's items, worn and carried: the player's
  into its bag, the AI's wearing those it has free places for. A garrison that wins
  takes none: they are lost. A victory's summary lists the items taken (the first
  three by name).
- On the shipped map the Ash Forge's warlord has the Dawnsteel Blade, the Bastion Plate
  and the Seal of Command, and the neutral blade dancer the Tempered Sword, the Riveted
  Hauberk and the Wayfarer's Charm (each wears what it has places for). The Quickening
  Locket and the Warding Stone lie in a guarded bag of goods (see "Treasures").
- Saves keep each figure's worn and carried items (format 10). An older save loads
  with nobody having any, the map's items included.
- Their pictures are the project's own (`assets/ui/gothic/worn.webp` and `supplies.webp`,
  drawn by `tools/ui`).

## Potions and scrolls

Decided by the project owner on 2026-12-16 (StepTree step 7.2, potions and scrolls, and
the battle action "Item"), and on 2026-12-29 (no "Item" button: in battle they lie in the
two sockets beside the player's face and are dragged with the mouse):

- Potions and scrolls are used up once used. **Potions go to the user's own side**
  (healing, curing poison and paralysis, stronger blows or less damage for one fighter);
  **scrolls go to the enemy** (fire on one, a storm on all, a binding that costs one its
  next turn).
- **In battle a hero uses them, instead of its own move**: they lie in the **two sockets
  beside the player's face**, and one is **dragged with the mouse onto the unit it is
  for**. **On the map a healing potion can be drunk** for the hero or anyone in its squad,
  in the hero's window.
- **An enemy hero uses its own** in battle; **the player's auto-battle does not**
  touch the player's.

*Default* rules and numbers, to confirm or change (`assets/data/items.toml`,
`src/game/world/battle.rs`):

- Seven of them, in the bag like any item (never worn, no limit):

  | Item | Kind | Does |
  | --- | --- | --- |
  | Healing Draught | potion | one wounded fighter of its side +50 health (never above whole) |
  | Purifying Draught | potion | one fighter of its side rid of poison and paralysis |
  | Draught of Might | potion | one fighter of its side strikes 25% harder for its next 3 turns (in a war cry's place) |
  | Stoneskin Draught | potion | one fighter of its side takes 30% less damage for its next 3 turns, on top of its armor |
  | Scroll of Fire | scroll | 45 damage to one enemy |
  | Scroll of Storm | scroll | 25 damage to every enemy standing |
  | Scroll of Binding | scroll | one enemy loses its next turn (sure, no damage) |

- A scroll reaches any enemy, whatever the hero's reach, and never misses; its damage is
  lessened by the target's armor and defence, as a blow's, and a ward against fire, air (a
  storm) or the mind (a binding) holds it off. Using one is the hero's turn,
  and counts as one of its turns for what lasts on it (a potion it drinks itself lasts
  its next turns, as a war cry does).
- **Each is there in a single copy** (the owner, 2026-12-29): a hero, the enemy's too
  (*default*), takes two supplies into a battle, of different kinds, one of each: the
  first two kinds that lie in its bag (*default*; the player chooses them by dragging them
  to its front, and each tells whether it goes). A used one's socket stays empty
  until the battle ends (*default*); whatever else is in the bag waits for the next
  battle. They are gray unless
  it is the hero's turn and someone can be given it. Under the pointer one tells its name,
  what it does and whom it is for. While one is dragged, whom it can go to is lit, on the
  field and on the cards, green for the player's own and red for enemies; let go anywhere
  else (or with Escape, or as the window loses focus) it goes back. Scrolls are dragged
  the same way, onto an enemy.
- The hero's name for what it uses rises over its head; a scroll plays the hero's swing.
- The enemy hero chooses as in Gallean: it heals one badly hurt (from about half its health
  gone) if that is more than its own blow takes; cures whoever needs it; and saves the rest
  until its side has less than 70% of the player's strength: then fire or a storm if it fells
  someone, a binding on the enemy whose blows are hardest, might or a ward on itself.
- What a hero used up is gone, also from what a victory over it takes.
- In the hero's window a healing potion is dragged onto the card of a wounded fighter, or
  onto the hero; a double click gives it to the hero (*default*). Other potions and scrolls
  are refused there: "It is used in battle only".
- On the shipped map the Ash Forge's warlord also carries a Healing Draught, a Stoneskin
  Draught, a Scroll of Fire and a Scroll of Storm; the blade dancer a Healing Draught, a
  Purifying Draught, a Draught of Might and a Scroll of Binding. The player's hero starts
  with none: they come as trophies and from bags of goods.
- Saves keep them in the bag as any item (format 10 still: only new item names).

## Treasures

Decided by the project owner on 2026-12-16 (StepTree step 7.3, treasures and bags of
goods on the map):

- Two kinds: a **treasure** gives gold and/or mana, a **bag of goods** gives items
  (weapons, armor, amulets, potions, scrolls).
- **The map sets** where each lies and what it holds: every new game is the same.
- A hero takes one **by stepping on its tile, walking through or stopping**; it is
  gone for good. The rival's heroes take them too (see "Rival", step 9.1).
- **The richer ones are guarded**: a neutral squad stands on the tile and has to be
  beaten first; the rest lie open.

*Default* rules and numbers, to confirm or change (`src/game/world/treasures.rs`,
`[[treasures]]` and `[[bags]]` of `assets/maps/plain/map.toml`):

- A treasure's gold and mana go to the player's treasury, a bag's items into the bag of
  the hero that stepped there (items to wear too: they are put on in its window).
- A note on a plate at the top of the map says what was found for four seconds:
  "Скарб: +150 золота · Мана Світанку +15", "Мішок з добром: Цілюще зілля, Сувій
  вогню" (four items by name, then how many more).
- Until they have models, each shows as a plate "Treasure"/"Bag of goods" under its
  tile, edged gray, hidden by the fog of war until seen; hovering the tile names it.
  The plate goes once it is taken.
- A guard is a neutral figure standing on the treasure's tile (as the blade dancer on
  the western mine); beating it leaves the tile free, and the hero steps on it after.
- `maps/plain` has four: 150 gold north-east of the start and 75 gold with 15 Dawn mana
  north-west of it, both open; a bag east of the start with a Healing Draught and a
  Scroll of Fire, open; and a bag in the green land to the south-west with the
  Quickening Locket, the Warding Stone and a Stoneskin Draught, guarded by a second
  blade dancer. (Victory asks for the rival's figures beaten, not the neutral guards:
  see "Rival".)
- Saves (format 11) keep which were taken, by tile; an older save loads with all of the
  map's still lying.

## Spells

Decided by the project owner on 2026-12-16 (StepTree step 7.4, research and the spell
book):

- **The faction's own mana pays**: learning a spell costs Dawn mana for the Order of
  Dawn, and so does each cast.
- **The Mage Tower opens the levels**: spells of the first level can be learned from the
  start; the second level needs the capital's Mage Tower, bought with gold as any
  building.
- **The faction's ruler owns the book**: one spell book per faction, opened with
  "Spells" on the map. Spells are cast on any tile the player has seen, each spell once
  a turn.
- **One spell a turn, learned at once**, if the treasury holds its mana.

Casting on the map, decided by the project owner on 2026-12-16 (StepTree step 7.5):

- **Spells on the map never kill**: damage leaves every fighter it reaches with at
  least 1 health; spells weaken a squad before a battle.
- **Only squads led by figures on the map** are targets: a city's or the capital's
  garrison is out of reach of the damage, healing and ward spells.
- **From the book, then the target**: under a learned spell the book shows "Cast". The
  book closes, a plate at the top says what to choose ("Sunlance: Choose an enemy squad
  · Esc to cancel"), a click on a tile casts the spell, Esc sets it aside.

*Default* spells and numbers, to confirm or change (`assets/data/spells.toml`):

| Spell | Level | Learning | A cast | What a cast does |
| --- | --- | --- | --- | --- |
| Sunlance (Сонячний спис) | 1 | 20 | 10 | 25 damage to each fighter of an enemy squad |
| Healing Light (Цілюще світло) | 1 | 20 | 10 | each fighter of a squad of yours +40 health |
| Morning Clarity (Ранкова ясність) | 1 | 15 | 5 | lifts the fog of war 5 tiles around |
| Shield of First Light (Щит першого світла) | 2 | 40 | 20 | a squad of yours takes 25% less damage until your next turn |
| Radiant Judgement (Сяйний присуд) | 2 | 50 | 25 | 50 damage to each fighter of an enemy squad |

(Learning and a cast in Dawn mana. The Ash Forge's book comes with the rival's turns.)

- "Spells" tops the column of buttons at the bottom right, over "Capital" (over
  "Squad" on a map without a capital). It opens over the dimmed map: the faction's mana,
  then a card per spell, a row for each level: its name, its level and what a cast
  costs, what it does, and what learning costs or why it cannot be learned now
  (learned, needs the Mage Tower first, one learned this turn already, not enough
  mana); "Learn" under the card. A learned spell's card is edged in gold, with "Cast"
  under it instead. "Back" or Esc returns to the map.
- Without a capital only the first level can be learned.
- Saves (format 12) keep the spells known, by name, and whether one was learned this
  turn; an older save loads with none known.
- Wizard's towers on the map also sell spells for gold, neutral ones too (see "Wizard's
  towers", step 8.2).

*Default* casting rules (`src/game/world/spells.rs`, `screen.rs`), to confirm or change:

- A cast is aimed at a tile the player has seen; a figure's body counts for its tile.
  Damage needs an enemy figure there, healing and the ward one of the player's own;
  Morning Clarity takes any seen tile.
- Damage and healing reach the leader and each unit of the squad alike; damage ignores
  armor. Healing stops at whole health.
- The ward lasts until its side's next turn begins: in a battle meanwhile the leader and
  each unit of the squad gain the ward's share as armor (up to 90, as a city's guard). A
  weaker or equal ward does not replace one already on the squad.
- A cast that would change nothing (no target there, everyone already down to 1 health
  or whole, the squad warded already, no fog left around the tile) is refused with a
  note, costs nothing and leaves the spell aimed. A cast that works is paid, says what
  it did on the plate at the top, and that spell waits for the next turn.
- The book's card of a learned spell says when it was cast this turn or the treasury
  lacks the mana for a cast; "Cast" is open only when it can be cast.
- A battle, a dialog or a view opened over the map sets an aimed spell aside; so does
  "End turn".
- Saves (format 13) keep the spells cast this turn, by name, and each figure's ward; an
  older save loads with none cast and nobody warded.

## Cities

Decided by the project owner on 2026-12-15 (StepTree step 6.3): a city is taken by
beating its garrison; its level (bought with gold) brings gold, heals, strengthens its
defenders and opens places in its garrison.

- A city stands on one tile (`[[cities]]` in `assets/maps/plain/map.toml`) with a
  level from 1 to 5 and a garrison that guards it: a squad's grid with nobody leading
  it. Cities start as nobody's.
- The player's hero ordered onto a city someone else holds walks up to it and fights its
  garrison, as it would an enemy squad; no way crosses such a city. Beating the
  garrison to the last fighter makes the city the player's, its garrison empty; the
  hero stays where it stood. A city nobody guards is taken by walking in.
- In a city of the player's the hero's squad and the city's garrison trade fighters as
  in the capital; the garrison takes no more fighters than its places (a large creature
  takes 2). Under the garrison, "Upgrade" raises the city a level for its price.

*Default* numbers, to confirm or change (`src/game/world/economy.rs`, `City`):

- Per level, a city brings its holder **25 gold** a turn, its fighters regain **10%** of
  their health as each of its holder's turns begins, and its defenders gain **5 armor**
  in a battle for it (level 5: 125 gold, 50%, 25 armor).
- The garrison has the level + 1 places: 2 at the first level, 6 at the fifth.
- The next level costs **200 gold** per level the city has: 200, 400, 600 and 800.
- What heals: the garrison, and a hero of the holder's standing in the city with its
  squad. A garrison of a city nobody holds heals too, as the player's turn begins, so
  a retreat does not leave it weakened for good. The capital heals as a level-5 city.
- `maps/plain` has two: a level-1 town south-east of the capital (a sentinel and a
  harbinger) and a level-2 one in the east (an aegis, a sentinel and a harbinger).
- Until they have models, a city shows as a plate "City · level N" under its tile,
  edged in gold when the player holds it, gray when nobody does; hovering the tile names
  it; a city the rival holds is edged red.
- Saves (format 8) keep every city: its holder, level and garrison. An older save gets
  the map's cities as they start.

## Merchants

Decided by the project owner on 2026-12-16 (StepTree step 8.1, the item merchant):

- **The map sets each merchant's wares**, one of each it lists: a ware bought is gone
  from that merchant for good.
- A merchant **buys the hero's items for a quarter of their price**.
- A hero of the player's trades by **stepping onto the merchant's tile**: the stall
  opens when it arrives, as the capital's screen does; clicking that hero again where it
  stands opens it again.

*Default* rules and numbers, to confirm or change (`src/game/world/merchants.rs`,
`src/game/world/merchant_view.rs`, the prices in `assets/data/items.toml`,
`[[merchants]]` of `assets/maps/plain/map.toml`):

- Every item has a price in gold. Weapons: Tempered Sword 150, Dawnsteel Blade 400.
  Armor: Riveted Hauberk 150, Bastion Plate 300. Amulets: Wayfarer's Charm 250,
  Quickening Locket 200, Seal of Command 350, Warding Stone 200. Potions: Healing
  Draught 50, Purifying Draught 40, Draught of Might 75, Stoneskin Draught 75. Scrolls:
  Scroll of Fire 100, Scroll of Storm 150, Scroll of Binding 120.
- A quarter is rounded down (a Draught of Might sells for 18).
- An item the merchant buys joins its wares at the full price, so it can be bought
  back; no gold comes of trading in a ring.
- A ware bought goes into the trading hero's bag, an item to wear too (it is put on
  in the hero's window). Only bag items are sold: worn ones come off in that window
  first. The bag has no limit, as everywhere.
- The stall shows the wares on the left and the hero's bag on the right, six to a page,
  each with what it is, does and costs ("Амулет · Броня +10% · 200 золота", "… ·
  продати за 50 золота"); the player's gold and the hero sit at the top. A ware the
  treasury cannot pay for is dimmed with its price in red and takes no clicks. A line
  under the columns says what the last deal did ("Куплено: Клинок світанкової сталі за
  400 золота"). "Back" or Esc returns to the map.
- Buying and selling cost no movement points and have no limit a turn; any of the
  player's heroes may trade.
- Until merchants have models, each shows as a plate "Merchant" under its tile, edged
  gray, hidden by the fog of war until seen; hovering the tile names it. Props keep off
  its tile, and any figure may stand on it.
- `maps/plain` has one, two tiles west of the start, selling the Dawnsteel Blade, the
  Bastion Plate, the Wayfarer's Charm, two Healing Draughts, a Purifying Draught, a
  Draught of Might, a Scroll of Storm and a Scroll of Binding.
- Saves (format 14) keep each merchant's wares left, by its tile; an older save loads
  with the map's wares.

## Wizard's towers

Decided by the project owner on 2026-12-16 (StepTree step 8.2, the wizard's tower):

- **A tower sells spells outside the book too**: the faction's own spells and neutral
  ones that belong to no faction's book (the recommendation was the book's own only).
- **Spells cost gold** at a tower, not mana.
- **No limits**: a tower sells the second level without the capital's Mage Tower, and as
  many spells a turn as the gold pays for; the book's one-a-turn rule is untouched.

*Default* rules and numbers, to confirm or change (`src/game/world/towers.rs`,
`src/game/world/tower_view.rs`, the spells and prices in `assets/data/spells.toml`,
`[[towers]]` of `assets/maps/plain/map.toml`):

- The name is "Wizard's Tower" (Вежа мага), apart from the capital's Mage Tower (Вежа
  магії).
- The map sets each tower's spells, six at most. A spell is knowledge: buying it takes
  nothing from the tower, and one the faction knows shows "Learned".
- A hero of the player's buys by stepping onto the tower's tile, as at a merchant's; the
  window opens when it arrives, and clicking that hero again where it stands opens it
  again. Buying costs no movement points.
- Neutral spells, to confirm or change:

| Spell | Level | A cast | What a cast does | Price |
| --- | --- | --- | --- | --- |
| Hawk's Eye (Око яструба) | 1 | 10 | lifts the fog of war 8 tiles around | 200 |
| Gentle Rain (Лагідний дощ) | 2 | 20 | each fighter of a squad of yours +70 health | 300 |
| Hailstorm (Градова буря) | 2 | 20 | 35 damage to each fighter of an enemy squad | 350 |

- A neutral spell is cast with the mana of the faction that knows it (Dawn mana for the
  Order of Dawn), once a turn, by the casting rules above; the book cannot teach it.
- The book's own spells cost gold at a tower: Sunlance 150, Healing Light 150, Morning
  Clarity 100, Shield of First Light 300, Radiant Judgement 400. A spell bought at a
  tower does not count as the book's spell of the turn.
- The window shows the player's gold and a row per spell: its name, its level, what a
  cast costs and does, and its price, "Learned", or the price and "Not enough gold" in
  red; only rows that can be bought take clicks. A line under the title says what the
  last purchase did ("Вивчено: Градова буря за 350 золота"). "Back" or Esc returns to
  the map.
- The book shows a card for each of its own spells and for each neutral spell known,
  after the book's own; a crowded row of cards gets narrower.
- Until towers have models, each shows as a plate "Wizard's Tower" under its tile,
  edged gray, hidden by the fog of war until seen; hovering the tile names it. Props
  keep off its tile, and any figure may stand on it.
- `maps/plain` has one, north-west of the start at (17, 21), selling Hawk's Eye, Gentle
  Rain, Hailstorm, Shield of First Light and Radiant Judgement.
- Saves (format 15) may name neutral spells among those known; a tower needs nothing
  saved. An older save loads as it is.

## Mercenary camps

Decided by the project owner on 2026-12-16 (StepTree step 8.3, the mercenary camp):

- **A camp hires out any kind, the faction's own too**: the map may give it neutral
  fighters, other factions' and the Order of Dawn's, even the later kinds of a branch
  (the recommendation was neutral and foreign ones only).
- **The camp fills up every week**: a mercenary hired is gone from the camp, and each new
  week the camp has all the map gives it again (the recommendation was one of each for
  good).
- **The map sets each mercenary's level**; the first if it gives none.

*Default* rules and numbers, to confirm or change (`src/game/world/camps.rs`,
`src/game/world/camp_view.rs`, `[[camps]]` of `assets/maps/plain/map.toml`):

- The name is "Mercenary Camp" (Табір найманців). The map gives a camp six mercenaries
  at most, each a kind and a level.
- A week is seven days: the camps fill up as the player's turn begins on days 8, 15,
  22... Mercenaries still there are not doubled.
- A mercenary costs three times the gold its kind is worth as a trophy, and a quarter
  more for each level above the first, rounded down to 5: Blade Dancer 150 (185 at the
  second level), Stonebound Sentinel 120, Crimson Harbinger 120, Gilded Aegis 150, Aegis
  Knight 90 (110 at the second level).
- A hero of the player's hires by stepping onto the camp's tile, as at a merchant's; the
  window opens when it arrives, and clicking that hero again where it stands opens it
  again. Hiring costs no movement points and has no limit a turn beyond the gold and the
  squad's leadership.
- A mercenary joins the hero's squad whole at its level, in the first free place the
  leadership allows: a fighter of hand-to-hand blows the front line first, others the
  back line first, each line top to bottom; the squad screen moves it after. A large
  creature needs a whole lane. A mercenary grows with experience like any fighter.
- The window shows the player's gold, the hero's leadership with the day new mercenaries
  come ("Лідерство 2 / 4 · Нові найманці на 8-й день"), and a row per mercenary left:
  its portrait, name and level, health, damage and reach at that level, and its price,
  or the price in red with why it cannot come (not enough gold, no leadership left, no
  free place); only those who can come take clicks. A line under the title says what the
  last hiring did ("Найнято: Танцюрист клинків · рівень 2 за 185 золота"). "Back" or Esc
  returns to the map.
- Until camps have models, each shows as a plate "Mercenary Camp" under its tile, edged
  gray, hidden by the fog of war until seen; hovering the tile names it. Props keep off
  its tile, and any figure may stand on it.
- `maps/plain` has one, east of the capital at (30, 26): a Blade Dancer at the second
  level, a Stonebound Sentinel, a Crimson Harbinger, a Gilded Aegis and an Aegis Knight
  at the second level.
- Saves (format 16) keep each camp's mercenaries left this week, by its tile, each by
  kind and level; an older save loads with the map's.

## Training camps

Decided by the project owner on 2026-12-19 (StepTree step 8.4, the training camp):

- **A lesson fills the fighter's experience bar**: the player pays gold for the
  experience it lacks, and it grows at once as after a battle, into the next kind of its
  branch or a level.
- **The hero trains too, not only the fighters it leads** (the recommendation was the
  fighters only): a level bought this way adds leadership and a skill to choose, as one
  won in battle does.
- **As many lessons as the gold pays for**: no limit a turn, a fighter or a visit.

*Default* rules and numbers, to confirm or change (`src/game/world/training.rs`,
`src/game/world/training_view.rs`, `[[training_camps]]` of
`assets/maps/plain/map.toml`):

- The name is "Training Camp" (Тренувальний табір). A camp has no stock and keeps
  nothing between turns, so saves do not change.
- A point of experience costs 1 gold: a lesson costs what the bar lacks (an Aegis Knight
  at 0 / 100 pays 100, a Paladin at the first level 150, at the third 300). The bar
  grows by half with each level, so each lesson costs more than the last.
- A fighter whose branch waits for a building of the capital takes no lesson: it would
  change nothing until the building stands. The row says which building ("Спершу
  потрібна будівля «Золочена зала»"). A fighter whose bar is already full and whose
  building now stands grows for nothing.
- Growing heals the fighter whole, as after a battle. The hero chooses its skills on the
  map once the window closes.
- A hero of the player's trains by stepping onto the camp's tile, as at a merchant's;
  the window opens when it arrives, and clicking that hero again where it stands opens it
  again. Lessons cost no movement points.
- The window shows the player's gold and a row for the hero and for each fighter it
  leads: the portrait, the name with the level and experience ("Паладин · Рівень 1 · 0 /
  150"), what the lesson gives ("+150 досвіду → рівень 2") and its price, or the price in
  red ("· Бракує золота") or the building the branch waits for; only lessons that can be
  had take clicks. A line under the title says what the last lesson did ("Навчено:
  Лицар Егіди → Позолочена Егіда за 5 золота"). "Back" or Esc returns to the map.
- Until camps have models, each shows as a plate "Training Camp" under its tile, edged
  gray, hidden by the fog of war until seen; hovering the tile names it. Props keep off
  its tile, and any figure may stand on it.
- `maps/plain` has one, south-west of the capital at (24, 29).

## Resource markets

Decided by the project owner on 2026-12-19 (StepTree step 8.5, the resource market):

- **A market trades gold and mana both ways**: the player buys any kind of mana it
  sells for gold and sells it any kind of mana it buys for gold. One kind of mana is
  traded for another through gold.
- **The map sets each market's rates** (the recommendation was one rate for every
  market): the gold a unit of each kind costs and the gold it brings.
- **Each market has a stock of each kind, filled up every week** (the recommendation
  was no limit): mana bought is gone from the stock until a new week begins.

*Default* rules and numbers, to confirm or change (`src/game/world/markets.rs`,
`src/game/world/market_view.rs`, `[[markets]]` of `assets/maps/plain/map.toml`):

- The name is "Market" (Ринок). The map lists what a market does with each kind of mana
  it trades: `buy`, the gold the player pays for a unit (none sold without it), `sell`,
  the gold the player gets for a unit (none bought without it), and `stock`, the mana
  it has each week. A market never pays more for a unit than it asks: such a rate pays
  what it asks, so no gold comes of trading in a ring.
- A click trades a lot of 10 mana, or what is left when less: the last of the stock, or
  the last of the treasury's mana. A lot the treasury cannot pay for is refused whole.
- Mana sold joins the market's stock and can be bought back. Selling has no limit: the
  market's gold never runs out.
- A week is seven days, as at the mercenary camps: as the player's turn begins on days
  8, 15, 22... each kind's stock is at least the map's again; more, from mana sold, stays.
- A hero of the player's trades by stepping onto the market's tile, as at a
  merchant's; the window opens when it arrives, and clicking that hero again where it
  stands opens it again. Trading costs no movement points and has no limit a turn beyond
  the gold, the mana and the stock.
- The window shows the player's gold and each kind of mana, and the day the new stock
  comes ("Новий запас на 8-й день"), then a row per deal, buying before selling for each
  kind: a swatch of the mana's color (Dawn pale gold, Ash ember red), what a click trades
  ("Купити 10 мани Світанку"), the rate with the market's stock or the player's mana
  ("10 золота за одиницю · у запасі 50"), and the gold it costs or brings ("100 золота",
  "+60 золота"), or in red why it cannot be made ("Бракує золота", "Цього тижня
  розпродано", "Немає мани на продаж"); only deals that can be made take clicks. A line
  under the title says what the last deal did ("Продано: 5 мани Попелу за 30 золота").
  "Back" or Esc returns to the map.
- Until markets have models, each shows as a plate "Market" under its tile, edged gray,
  hidden by the fog of war until seen; hovering the tile names it. Props keep off its
  tile, and any figure may stand on it.
- `maps/plain` has one, north-west of the start at (22, 22): Dawn mana for 10 gold a
  unit, bought back for 5, 50 a week; Ash mana for 12, bought back for 6, 30 a week.
- Saves (format 17) keep each market's mana left, by its tile and kind; an older save
  loads with the map's stock.

## Ruins

Decided by the project owner on 2026-12-19 (StepTree step 8.6, ruins with a guard and
treasure):

- **Gold and items**: the map gives each ruin its gold and its items; the gold goes to
  the treasury, the items into the bag of the hero that beat the guard, as from a bag of
  goods.
- **A squad inside guards them**: nobody leads it and it is not seen on the map, as a
  city's garrison; a hero walks up to the ruins and fights it from the next tile.
- **Looted ruins stay**, empty: a plate says "Looted ruins" (Пограбовані руїни), and a
  hero walks through them.
- **The guard's wounds stay**: those who fell are gone for good and the wounded never
  heal, so a guard can be worn down over several attacks.

*Default* rules and numbers, to confirm or change (`src/game/world/ruins.rs`,
`[[ruins]]` of `assets/maps/plain/map.toml`):

- The name is "Ruins" (Руїни). The map lists each ruin's `gold`, its `items` by name and
  its `guard`, units by kind and place as in a squad (whole, at the first level; all six
  places are open).
- The battle is a garrison's: the guard stands on the ruins' tile, its name over its
  cards is "Guard" (Варта), and unlike a city's garrison it gains no armor from the
  ruins. The battle's own trophies (gold for the fallen) and experience come as in any
  battle.
- Beating the guard to the last fighter loots the ruins at once, as the battle ends: a
  note on a plate at the top of the map says what was found for four seconds ("Руїни:
  +250 золота · Печатка проводиря, Сувій бурі"). A hero that retreats or loses takes
  nothing.
- Ruins a map leaves unguarded are looted by stepping on them, as a treasure; ruins that
  hold nothing are a map's mistake and left off.
- The guard's survivors keep the experience a battle gave them, as a garrison's do.
- Until ruins have models, each shows as a plate under its tile, edged gray, hidden by
  the fog of war until seen; hovering the tile names it. Props keep off its tile; the
  guard does not count toward victory, as a city's garrison does not.
- `maps/plain` has one, north-east of the start past the gold mine at (32, 21): two
  Underdark Blade Dancers in front and a Crimson Harbinger behind, keeping 250 gold, the
  Seal of Command and a Scroll of Storm.
- Saves (format 18) keep each ruin by its tile: whether it was looted and its guard with
  its wounds; an older save loads with the ruins as the map places them.

## Rival

Decided by the project owner on 2026-12-19 (StepTree step 9.1): the Ash Forge plays its
own turns on the map.

- **Its heroes take and beat the weaker.** Each goes for the nearest thing worth having:
  a mine or source, a city, the capital, a treasure or ruins that are not its own. It
  attacks a hero of the player's, a neutral guard or a garrison only when it reckons its
  squad stronger.
- **It sees the whole map**: the fog of war is the player's alone.
- **Its battles without the player's hero are fought at once**, by the battle rules,
  unseen: against neutral guards, a city's garrison or the capital's. A note at the top
  says how it went. When it attacks a hero of the player's, the battle opens and the
  player plays it as any other.
- **Its heroes walk where the player can see them**, the view following them; out of
  sight a move is done at once.

*Default* rules and numbers, to confirm or change (`src/game/world/ai.rs`,
`src/game/world/clash.rs`, `src/game/world/screen.rs`):

- **Who is whose.** A figure is the player's, the rival's or neutral. A map marks a
  neutral with `neutral = true` (`maps/plain`: both blade dancers); neutrals never move
  and take nothing. Every other figure not the player's is the rival's (the Ironbound
  Warlord).
- **Turns.** "End turn" hands the day to the rival: a plate "Хід суперника" shows at the
  top, the player's buttons wait and nothing can be ordered or saved. Its heroes act
  one by one; the player's next day begins when the last is done, with an autosave as
  before.
- **Choosing a goal.** A hero goes for what it reaches in the fewest turns; of those the
  worthiest (the capital 100, a hero 60, a city 50, a mine or source 40, ruins 30, a
  treasure 20, a neutral guard 10); then the nearest. It attacks from the next tile
  (the attack takes half a turn's points, as the player's does). Once there it picks again
  while its points last; a goal too far for this turn is walked toward.
- **Stronger.** The hero fights three trial battles by the rules against what it would
  attack, unseen and changing nothing; it attacks if it wins more than half. Trials and
  real battles are the same rules: its hero uses its potions and scrolls, the defenders'
  hero none, its own hero may leave a lost battle (see "What a fighter does on its own"), and
  a battle unended after 70 rounds is nobody's.
- **What a battle out of sight leaves.** As a shown one: the fallen are gone, the living
  keep their wounds and the experience. The beaten hero's items go to the winner if
  its whole squad fell; if it got away it steps a tile back with them. A garrison takes none. A city whose garrison falls is the rival's; ruins whose guard
  falls are looted by it. The note "Залізний воєвода — Танцюрист клинків: перемагає
  Залізний воєвода" shows when the player sees the tile or the place was the player's.
- **The capital.** Its garrison fights with the armor of a level-5 city (25). The rival
  beating it, or walking into it with nobody in its garrison, takes the capital: the
  game is lost ("Вашу столицю захоплено.").
- **Victory** comes as the rival's last figure falls; neutral guards need not be beaten,
  and a map without a rival is not won. **Defeat**: the capital lost, or no figure of the player's left and no
  capital.
- **Its treasury.** The rival's mines, sources and cities pay it as its turn begins, and
  its heroes keep the gold and mana of the treasures and ruins they take, and wear or
  carry the items. It spends nothing yet (hiring comes later). Its fighters grow with
  no branches to wait for, as before.
- Not yet: the rival does not visit merchants, towers, camps or markets, does not cast
  spells, and does not heal beyond what its cities give.
- Saves (format 19) keep which figures are neutral and the rival's gold and mana. An
  older save had no figure but the player's move, so a figure standing where the map
  places a neutral of its kind loads as neutral; the others are the rival's.

## Hotseat

Decided by the project owner on 2026-12-19 (StepTree step 9.2): two people can play at
one computer.

- **"Нова гра" asks** "Хто грає за Кузню Попелу?": "Проти комп'ютера" or "Удвох".
- **The Ash Forge as it is.** The second player commands the warlord and whatever it
  takes (mines, cities, merchants, camps). It has no capital and no spells of its own
  until the scenario format (step 10.1) gives it a capital.
- **Each side has its own fog and a curtain.** A player sees only what their own figures
  saw. Between turns an opaque curtain hides the map: "Хід Кузні Попелу — Передайте мишу
  гравцеві Кузні Попелу." with "Почати хід" and "Головне меню".
- **The defender is played by the computer.** The attacker plays the battle; the other
  side's squad fights by the AI's rules.

*Default* rules, to confirm or change (`src/game/world/screen.rs`):

- The curtain shows on a new game, on loading and at each person's turn. Enter lifts it,
  Esc asks to return to the main menu. The autosave is written as the turn begins.
- After "Почати хід" the view goes to the side's selected hero, or its first.
- The day label names the side: "День 2 · Кузня Попелу". The gold shown is the side's.
- The capital, the spell book and the wizard's towers stay closed to the Ash Forge.
- A person's hero carries trophies in the bag, the defender's too; the computer's wear
  them.
- The Ash Forge's hero attacks the capital as a battle against its garrison (armor 25);
  winning ends the game: "Кузня Попелу перемагає! Столицю Ордену Світанку захоплено."
  The Order of Dawn wins with "Орден Світанку перемагає! Усіх воїнів Кузні Попелу
  переможено."
- Garrisons heal at the Order of Dawn's turn; the Ash Forge's heroes heal in its cities
  when a person plays it. A skill choice waits for the hero's own side's turn.
- Saves (format 20) keep `hotseat`, the side whose turn it is (`side`) and the Ash
  Forge's fog (`rival_seen`). Older saves load as games against the computer.

## Diplomacy

Decided by the project owner on 2026-12-19 (StepTree step 9.3): the Order of Dawn and
the Ash Forge can be at war, at peace or allied. A game begins at war.

- **Peace means no attacks.** Neither side attacks the other's heroes, cities or
  capital, nor takes its mines and sources. **An alliance** is the same, and each side
  also sees what the other's figures see. A game can be won only by war.
- **The computer weighs its might.** It accepts peace when it is the weaker side, and an
  alliance only after 7 days of peace.
- **War from the next turn.** A person declares war on their own turn; it begins with
  that side's next turn. The computer never breaks a treaty.
- **Offers are answered on the other side's turn.** With two players the offer waits for
  the other person: after they lift their curtain, the dialog "Пропозиція — Орден
  Світанку пропонує мир." asks "Прийняти" or "Відмовитися".

*Default* rules, to confirm or change (`src/game/world/diplomacy.rs`,
`src/game/world/screen.rs`, `src/game/world/clash.rs`):

- **The "Дипломатія" button** stands above "Заклинання". Its dialog names the stance and
  since when ("Мир із Кузнею Попелу триває з дня 1."). At war it offers "Укласти мир";
  at peace "Укласти союз" or "Оголосити війну"; in an alliance "Оголосити війну".
  Declaring war asks first: "Оголосити війну? — Війна з Кузнею Попелу почнеться з
  вашого наступного ходу."
- **Steps go one at a time:** peace from war, an alliance from peace. War can be
  declared from peace or an alliance.
- **One offer at a time.** While it waits, "Дипломатія" only says so ("Ваша пропозиція
  чекає відповіді…"); a declared war that has not begun says when it will. An offer
  is answered before anything else: Esc does not dismiss it (it asks about the main menu,
  as on the curtain), Enter accepts.
- **The answer reaches the proposer as a note** at the top as their next turn begins
  ("Кузня Попелу погоджується на мир.", "… відмовляється від союзу."), and so does a
  declaration of war ("Кузня Попелу оголошує війну: вона почнеться з її наступного
  ходу."). Against the computer the answer comes at once.
- **Might** is the sum over a side's heroes' squads, its cities' garrisons and (for the
  Order of Dawn) the capital's garrison of each fighter's health times its average blow
  (a healer's blow counts as 1). The computer is weaker when its might is below the
  proposer's.
- **The computer never proposes** a treaty or declares war itself; it only answers.
- **At peace** a click on the other side's hero, city or capital gives the note "Мир із
  Кузнею Попелу: нападати не можна.". Its cities and capital are closed tiles; its mines
  and sources can be walked over but are not taken. Spells reach only one's own squads
  and those of sides at war. The circle under a selected hero at peace is gold, not a
  foe's red.
- **Shared sight** comes from the alliance on, from the ally's figures only (not its
  cities); what was seen stays seen after the alliance ends.
- Saves (format 21) keep the stance, since when, a declared war, the waiting offer and
  the news to give (`[diplomacy]`). Older saves load at war.

## Spies

Decided by the project owner on 2026-12-19 (StepTree step 9.4):

- **A spy is a hero hired in the capital** who walks alone and leads nobody.
- It may **scout**, **steal** a share of a side's gold, or **poison** a squad or a
  garrison.
- **One deed a turn**, and it **may be caught**.

*Default* rules and numbers, to confirm or change (`src/game/world/spy.rs`,
`src/game/world/hire.rs`):

- There are **five**, the owner's own models (2026-12-30), told apart by looks and size
  only: the **Spy of the Order** (Шпигун Ордену), hooded, in a blue cloak; the
  **Mountain Spy** (Гірський шпигун), a red-bearded dwarf, the smallest; the **Horned
  Spy** (Рогатий шпигун), with burning eyes; the **Bone Spy** (Кістяний шпигун), a
  skeleton in rags; the **Forest Spy** (Лісовий шпигун), in a cloak of leaves.
- Each has 60 health, a blow of 10-16 and initiative 60. The Order of Dawn's capital hires
  its own for **150 gold**; the other four wait for factions of their own, and a map may
  place any of them.
- A click on someone else's hero, city or capital sends the spy up to it; next to it a
  window offers the three deeds. The spy pays for the way there, and a deed takes the
  rest of its turn, as the way's last number tells; "Back" costs nothing more.
- **Scouting** always works, against anyone: the fog lifts 8 tiles round the mark and
  its squad or garrison shows, only to look at.
- **Stealing** takes a fifth of the side's gold, **poison** a quarter of each fighter's
  whole health and never kills. Each works 7 times in 10; a spy caught at it is put to
  death.
- Stealing and poisoning need a side at war; a neutral can be poisoned but keeps no
  gold. A treaty leaves only scouting.
- A spy takes no mines, cities, treasures or capital, and is attacked as any hero.
- The computer hires no spies yet.

## The ground

Asked for by the project owner on 2026-12-27: no sprites anywhere; `maps/plain` is flat and
shows every type of ground; each looks like its counterpart in the original, but better and
in 3D; and it is alive. The ground's own surface came first; plants stand on it since
(see Plants), and stones and bones (see Stones and bones).

| Land | Surface | What moves |
| --- | --- | --- |
| 1, green | thick low grass | |
| 2, burning | even, rough black rock, a few short cracks with lava in them | the lava flows under a dark drifting skin; now and then a surge of heat runs through a stretch of it |
| 3, dead | the burning land's rock gone cold: ash gray, with dried mud, pale dust and a little mold | mist creeps over it |
| 4, snow | smooth fresh snow, a scan of the real thing | snow blows over it in gusts |
| 5, neutral | the green land's grass, dried to dull olive and hay | |
| 6, autumn | the green land's grass, turned orange and olive | |

- The green land's low grass is a model the owner chose, "Emerald Carpet" (CC0, see
  `assets/models/carpet/SOURCES.md`), and the autumn land is made of the same grass, its greens
  turned to russet, orange and gold (the owner's wish, 2026-12-28), and so is the neutral
  land, dried out (their wish, the same day). The burning land is a model the owner gave the same day, a wall of
  volcanic rock laid flat, "a little rougher, as it is too smooth, and some animation for the
  lava". The dead land is that same rock, turned the other way, without lava and in its own
  color (their wish, the same day). The snow is a CC0 scan (ambientCG). See
  `assets/textures/lands/SOURCES.md`. No picture of the original is used.
- They have real depth: what stands out hides what is behind it and casts a shadow,
  whichever way the view is turned (`shaders/ground.wgsl`).
- Grass is drawn on that ground rather than raised out of it: raised blades
  looked like combs of wax from close by (the owner's remark, 2026-12-27). Close up a
  fine texture of grain sharpens rock.
- **The ground is only ground** (the owner's decision, 2026-12-28): nothing lies in its
  textures or its relief. Branches, bones and stones are models of their own that
  stand on it, placed at random by rules (see "What stands and lies on the ground" below). For an
  evening such things were a part of the ground's relief; the owner turned that down.
- Lava must not look like a cartoon (the owner's remark, 2026-12-27): it lies level in its
  cracks, orange at heart and dull red at the rim, and turns yellow only where a surge runs.
  About a quarter of the lava of the owner's model is kept, its dark cracks are filled up, and
  the rock is more than twice as even as the wall was (their wishes, 2026-12-28).
- *Default:* motion is local and comes and goes, never a whole land at once.
- The ground stays sharp while the camera moves (the owner's wish, 2026-12-27): the last
  sharp picture moves with it until the next is ready, see Cache in `shaders/ground.wgsl`.
- *Default:* on `maps/plain` the lands lie in two rows of three: snow, green, autumn; dead,
  neutral, burning.

### Plants

Asked for by the project owner on 2026-12-27: their own three models (made with Meshy AI,
rebuilt at about 5000 triangles each) stand on the map: a tuft of grass, daisies in the
grass, dry tall grass. They are real geometry, not pictures turned to the camera, and sway
in the wind. The files are not in the repository (license not settled); without them the
map is its ground only.

Decided by the owner the same day: **most of the green land is the bare low carpet**, and
tall grass stands on it in a few loose groups: about 7.5 % of the tufts that first covered
the land. (All of them, half, 15 % and none were tried before.) The owner chose the color
too: the carpet is a deep dark green, about (25, 56, 14) on the screen, and the tall grass a
little lighter, so the two do not merge. Plants sit a little in the ground (`sink`), or
their outer blades, which begin higher, would seem to float. And **grass bends as grass does**: every blade from its own root,
in waves that run over the field with the wind, springing back, with lulls between gusts.
The wind blows seldom (the owner asked for less, 2026-12-28): a place has it about a sixth
of the time, ten seconds or so and then a longer calm, and it blows but little snow about.
The owner accepted that wind, and asked for the first grass and flowers of this game's own
to go: the flowers the shader drew are gone from every land and the green tufts painted on
the neutral one too. The low grass painted between the tufts of the lawn gave way to a model the
owner chose, "Emerald Carpet": its thick bottom is the ground. Its longer blades (about 5000
triangles a tile from close by, fewer from afar), which move a little in the wind, are made
but stand nowhere for now.

On 2026-12-28 the owner chose **lavender for the snow** and asked that **snow lie on
flowers and stones, "not on all and not much, for contrast"**: about 40 % of the snow land's
stones and lavender stalks carry it, on what faces up, in uneven caps (`snow` and
`snow_depth` of a rule; `shaders/props.wgsl`). It is always there, and does not fall or
melt.

The same day the owner asked for **snowstorms on the snow land, now and then, in random
places**, so that the snow is seen flying, and left the rest to the game. *Default*: one at a
time; it gathers over a place 3.6 to 5.4 tiles from middle to rim (6 to 9 at first; the owner
asked for 40% less), blows for 16 to 26 seconds while drifting slowly with the wind, and dies
down; then 25 to 60 seconds of quiet. White flakes do
not show on white snow, so the ground darkens under it as under a cloud; veils of powder run
low over the ground, and the lavender bends. It is only to be looked at: it slows, hides and hurts
nobody, and is not saved (`[land.snowstorms]` in `lands.toml`;
`src/game/world/snowstorms.rs`; `shaders/snowfall.wgsl`).

The same day the owner asked that the plants be **made over for the dead and the burning land,
so that when the land changes the plants change too**. At first they were the same models in
other colors; the owner turned that down: **living models must change into dead ones**, "better
keep the stem and make it dead somehow, and the same for the legions". So these two lands
have models of their own (`tools/plants/stems11.py`):

- the dead land: bare stalks, half of them broken over; flowers that hung their heads and dried up;
  gnarled little trees without a leaf, and stumps;
- the burning land: the same burnt down to the stem, black, shorter and with fewer limbs, a last
  ember at the ends of some.

A tile that changes hands keeps its places: where a tuft stood green, broken stalks stand
(`places` of a rule). They are stiff and hardly stir in the wind.

*Default* choices, to confirm or change (`[[land.grows]]` in
`assets/data/lands.toml`):

- Tall grass, daisies and a few dry stalks grow in patches on the green land, olive tufts and a few stalks on
  the neutral one, golden stalks on the autumn one, a few bunches of lavender on the snow.
- Not all of it lives through the change: the dead and the burning land keep a part of the green
  one's tufts and daisies. The rocks all stay, and only their moss changes.
- Dead trees and stumps have places of their own, on the dead and the burning land only.
- Lavender and bones have places of their own.
- They only decorate: nobody is stopped or hidden by them.
- A land brings its own: when tiles change hands, the plants and their shadows come and go
  with the ground.
- Their colors are toned to the ground they grow on; the models themselves are not changed.

### Stones and bones

On 2026-12-28 the owner gave a model of four mossy rocks and asked to **spread the stones over
the different lands**, and for the dead land **bones with skulls, a small number, for the
mood**. Seven small stones came the same day out of another model of theirs, for the snow.

- The four rocks stand apart, each at about 1400 triangles. Each has three pictures: green
  moss, the moss dried up, and bare rock.
- *Default:* mossy rocks on the green land; under dried moss on the neutral and the autumn
  land, redder on the latter; bare on the snow (most with snow on them), gray on the dead
  land and black on the burning one. Small stones lie on the snow, the neutral and the
  burning land. The largest rock is a little under half a tile wide.
- They lie on the battlefield too, where a fighter fell (see "Death").
- The bones are this game's own (`tools/plants/bones10.py`): a skull, a thigh bone and
  half-buried ribs, in twos and threes, in a few places of the dead land only.
- **They sit in the ground, not on it** (the owner's remark, 2026-12-28: "as if they were
  levitating"). A rock is sunk past its widest place, so that its sides go into the ground and
  never curve back under it, and the ground climbs its foot unevenly, a crumb higher here and
  lower there, instead of cutting it off along a straight line. It climbs under a hundredth of
  a tile: what it covers is left out, and more of that was a gap one saw under a rock
  (`sink` in `props.toml`, `dug` in `shaders/props.wgsl`). The ground is darkest right at its
  foot, on the sun's side too (`FOOT_SHADE` in `scenery.rs`), and the mist of the dead land
  parts round it: over a hidden shadow a rock would float again. Fallen leaves lie on the
  ground or on one another, each on the bare ground with its own dark under it.
- They only decorate, as the plants do.

### What stands and lies on the ground

The owner showed the original's dead land and snow on 2026-12-28 and asked for the like on every
land; how, they decided after a first try: **every such thing is a separate model**, "be it
grass or skulls; ground is ground", and the map's generator is to place them by conditions
such as "at random". The rules are data (`[[land.grows]]` in `assets/data/lands.toml`: how often, how
many, how large, in what patches), and where things come to stand follows from the map's `seed`.

*Default*, what each land has besides its plants and stones:

| Land | What lies or stands there |
| --- | --- |
| green | fallen branches under moss |
| burning | charred branches |
| dead | bleached branches, claws of bone |
| snow | nothing more |
| neutral | a dry branch here and there |
| autumn | brown branches, maple and brown leaves (the owner's models) blown together |

No paved road, no crags and no basalt columns: this game's own models of them were tried and
the owner had them removed (2026-12-28).

A branch lies on where the land changes, and is mossy, brown, bleached or charred by it.
*Default:* they only decorate and stop nobody.

## The windows' look

Asked for by the project owner on 2026-12-29: the battle's and the hero's windows **in a
modern gothic dark fantasy style**, then **after two mockups of the owner's own**, and
**nothing in the inventory yet**: blackened iron, thorns, red and green stones, bone and
parchment, embers, and no skulls (the owner had them taken off the frames, 2026-12-29); the
stone buttons stay as they are. The texts are in Alegreya, a serif font. The battle's
window **is the owner's mockup itself** (asked for a second time the same day, "make it look
like this"): its frames and its field (`assets/ui/battle`, `assets/battle`), cut out of it
by `examples/cut_battle_window.rs`, with openings for what is alive. Its posts stand at the
screen's very edges, without the mockup's strips of wall beyond them, and its foot, which
the mockup's edge cuts off, is whole (the owner, the same day) and drawn anew: enlarged,
the mockup's was a blur there (piece "foot" of `tools/ui/gothic.py`). The hero's window is
the project's own drawing after the other mockup (`assets/ui/gothic`, by `tools/ui`).

**The battle** is fought on a field of its own, a picture of a burnt land before ruined
castles, not on the map any more. *Default:* one field for every land, until others are
drawn. It is seen from above (25 degrees) and from afar, so that the farthest fighters
are three quarters of the nearest ones' size. The fighters stand close together on **a grid
that is always shown, turned by 45 degrees** (the owner, 2026-12-29), a cell each: three
rows of two a side, the player's at the far left, the enemy's at the near right. The cell
of whoever acts is lit gold, of whom it may strike red, of whom it may help green. Each
squad looks along the grid at the other (the owner), so that the player's fighters show
their faces and the enemy's their backs; one that struck aslant turns ahead again.

**An attack is a click on whom to strike**, on the field (the fighter or its cell) or on
its card; there is no button for it (the owner, 2026-12-29). Healing and a war cry work
the same way on the player's own.

Each squad's cards are in a thorny frame at its edge of the screen, two by three, with
green stones for the player's and red ones for the enemy's; a large creature's card takes a
whole row, with a wide picture of its own if it has one. In the bottom corners a round frame
shows one fighter of each side, its name and health on the plate of bone beside it: **whoever
acts** (the owner, 2026-12-29), else whoever is pointed at or struck, else its leader
(*default*). The orders are medals in the hub between the plates: defend, a shield,
at the top, then against the clock retreat, auto-battle and wait; the one pointed at says
its name over the hub. The two sockets beside the player's face hold its hero's potions and
scrolls (see "Potions and scrolls"); **only a hero has any** (the owner), so the sockets
themselves are gone, and the plate runs up to the face, while another fighter is shown there.
The round and whose turn it is stand in a line at the
top; what a click does is told under it in the first round only (*default*). A card's
frame, not the card itself, lights up as its fighter's cell does (the owner); the portrait
of one that fell or left goes gray.

**A window tells of a fighter** (the owner, 2026-12-29), opened from its picture or its
model. It is a parchment scroll hanging from a rod, as the owner showed it (2026-12-30): on
the left the face in a frame of twisted branches, under it the name and a few words about the
fighter; on the right two blocks of rows in dark ink, every number as the battle has changed
it. First what it is: level, experience (what it has, what the next step takes, and in
brackets what the victors get for it), health, armor, what never harms it, what does not the
first time. Then how it strikes: with what, accuracy, damage, what the blow is made of,
initiative, whom it reaches, how many it falls on. What an affliction adds stands after a
slash ("Fangs / Poison", "80% / 90%", "65 / 15"). *Defaults:*

- Under the rows, only when there is any: what it inflicts and for how long, drains, how it
  helps, and in red what lasts on it now. Under the name: that it is a hero, a large
  creature, that it fell or left.
- What a unit strikes with and the words about it are its `strike` and `about` in
  `units.toml`, in both languages; those of the first eight units are a first try. A unit
  without a `strike` shows what its blows are made of.
- **Only the right button** opens it (the owner, 2026-12-29), on anyone: a card, a face in the
  corner, a figure or its cell, one that fell too. On another fighter it goes over to that
  one. The left button strikes and helps, and does nothing where there is neither to do.
- Any click, Esc, Enter or Space closes it. Nobody new acts while it is open.

**Death** goes as in Gallean (the owner, 2026-12-29): the blow's own pose, the sight of a death
over the body, and what is left of it in its cell to the battle's end. *Defaults:*

- A kind with a clip of its own falling plays that and lies there. The others (all of them
  for now) reel from the blow and freeze, then crumble away raggedly from the top down in about a
  second and a half, the edges glowing; the battle waits for it.
- What leaves the body is its kind's (`death_effect` in `units.toml`): **embers** and black smoke (the
  harvester, the horned spy), or pale **souls** and cold mist (the archlich, the dracolich,
  the other spies).
- Under it a small heap of **bones** comes to lie, the dead land's own models, larger for a
  large creature; no two heaps lie alike.
- One raised again is put together the other way round, and its bones are gone.

**The hero** ("Squad" on the map, for a hero that stands in no garrison): on the left it
looks out of a square frame over its squad (the owner, 2026-12-29: it was round before), its
name beside it; beside them a parchment tells of the hero: its level, moves, leadership and sight, and under them **always its leader's abilities** (the
owner, 2026-12-29); on the right the hero itself stands in a chamber between ten places for
what it wears, over its bag (see "Items"). By the rules a hero wears a weapon, an armor and
two amulets; the other six places are the mockup's and mean nothing yet. An empty place
shows the mockup's own sign (the owner, 2026-12-29); by the rules of now the banner's and
the ring's take the amulets. A **double click on the player's hero** on the map opens its
squad (the owner, 2026-12-29), as "Squad" and P do; at a merchant's or another place it goes
before that place's window (*default*). Behind the window the map goes on, darkened by a plain
black backdrop of opacity 0.6 (the owner, 2026-12-29).

**The hero there can be turned round** (the owner, 2026-12-30): held with the left button and
dragged aside, it turns with the pointer, once round over the chamber's width, to be looked at
from every side. *Defaults:* it stays as it was left until the window opens again; the pointer
over it is the closing gauntlet; a hero a spy looks at turns too.

**A hero may be given a name** (the owner, 2026-12-29), only a hero, never the fighters it
leads. *Defaults:*

- In the hero's window a click on the name, which a quill stands beside, lets it be typed; it
  is all selected at first, so that typing writes it anew. Enter or a click elsewhere keeps
  it, Esc leaves it as it was. The game's keys do nothing meanwhile.
- A name has up to 20 letters of any language. An empty one, or the kind's own, calls the
  hero by its kind again ("Archlich").
- The hero goes by it everywhere it is named: in its squad, in battle and the lines after it,
  at the merchant's and the training camp, as it chooses skills, to the other player's spy.
  Saves keep it (format 22).

**Windows appear and disappear** (the owner, 2026-12-29) by opacity alone, never by size: they
come in 0.1 s and are gone in 0.02 s. So do whatever comes over the map, the window that tells
of a fighter, every question, and the dark around them. **An open window is not see-through**; only the backdrop
around it is (the owner, the same day).

**The mouse pointer tells what a click would do** (the owner, 2026-12-29: as in Gallean).
The pictures are this game's own (`assets/ui/pointers`, rendered by `tools/ui/pointers.py`);
what each stands for is Gallean's:

| Pointer | Where |
| --- | --- |
| a dagger | anywhere else: walking, buttons, windows |
| an open gauntlet | over a hero of the player's to select; over whoever would take the potion or scroll dragged there |
| a gauntlet closing on an amber stone | something to pick up on the way's end; the hero in its window, to turn it round |
| a raised finger in violet fire | an enemy to attack, on the map or in battle; where the aimed spell works |
| a dark fist | an enemy the one acting cannot strike; where the aimed spell does nothing |
| the dagger with a blue stone, pale where nobody can be helped | one of the squad's own, for a healer or whoever strengthens |
| a scroll and a sword | a spy's mark |
| a town under a glass, a gate, a purse beside the dagger | a city to look into, one to enter, a merchant or another place |
| an hourglass | a game loads; another side has its turn |

It is the system's own pointer, so it does not lag behind the hand when frames are few.

**Fighters are dragged as in Gallean** (the owner, 2026-12-29), here and in the capital's and
the cities' screens: once the pointer has gone a few pixels with a card, the card follows it,
and every place the rules let it go to lights up; let go there, it stands there and whoever
stood there takes its place. Let go where it may not go, it stays, and the hint says why.
The right button on a fighter opens the window that tells of it, as in battle; beside a
garrison a double click on the hero opens its own window, and "Close" there leads back.
Gallean's place for dismissing a unit is not taken: there is no such rule here.

A unit without a portrait shows a hooded guardian's. The capital's and the cities' screens
have the new cards in their old places (*default*).

## Graphics options

The options on the Settings screen's Graphics pages change the 3D picture (the owner's
request, 2026-12-30: "make the graphics settings take effect"; until then they were only
stored). What each comes to, in numbers, is in one place: `src/game/settings/quality.rs`.
All of the below are *defaults*.

- **Ultra is the game as it is made to look.** Lower levels only take work away.
- They take effect when a game is opened from the menu; the Settings screen cannot be opened
  during one.
- **Overall Quality** sets everything that is about quality. What changes the look
  (Image Sharpening, Bloom, Depth of Field, Motion Blur, Color Grading, Vignette, Film Grain,
  Chromatic Aberration) is not a part of it and is off until the player switches it on.
  Settings saved before (version 2 and older) had some of it switched on although nothing was
  drawn, so it is switched off once when they are read.
- The windows, the texts and the battle's figures' cards stay whole and sharp whatever the
  options: only the 3D layer's picture is drawn smaller or finished.

| Option | What it changes |
| --- | --- |
| View Distance | how near the simple models take the place of the whole ones |
| Resolution Scale | the size of the 3D layer's picture, 50–100 % of the screen |
| Dynamic Resolution, its target | shrinks that picture (down to 50 %) while frames take longer than the target, and grows it back; it never asks for more frames than V-Sync and the frame limits let through |
| Anti-Aliasing | off, FXAA (the finished picture's edges are smoothed) or MSAA 4×; FXAA where the graphics card has no MSAA |
| Image Sharpening | sharpens the 3D layer's picture |
| Texture Quality | the largest pictures on models and ground: 256, 512, 1024, whole |
| Texture Filtering | how pictures seen at a slant are read, up to 16 samples |
| Material Quality | the ground's fine grain close up, and the crumbling edges of snow and soil |
| Shadow Quality | the ground's own shadows, and how fine the soft shadows under things are |
| Shadow Distance | from what zoom on the ground has its own shadows |
| Contact Shadows | the soft shadows under things |
| Effects Quality | the lava's motions; the battlefield's mist and dancing fires |
| Particle Quality | the glow of embers and souls, and smoke |
| Particle Density | how many embers, souls and snowflakes there are |
| Terrain Quality | how finely the ground's depth is followed; on Low it is flat |
| Foliage Quality | how near plants become simple |
| Geometry Quality | how near stones and other things become simple |
| Object Detail | the share of stones, leaves, branches and bones |
| Vegetation Density | the share of plants; the lawn is always whole |
| Fog Quality | the mist on the ground |
| Weather Effects Quality | the powder on the wind and the veils of a snowstorm |
| Post Processing Quality | how smooth Bloom, Depth of Field and Motion Blur are |

What there is nothing of in the game yet is listed as not available: Global Illumination,
Ambient Occlusion, Spell Effects Quality, Reflection Quality, Water Quality, Water
Reflections, Volumetric Fog, Light Shafts, and an upscaler (FSR, DLSS…).

## Map handling

Asked for by the project owner on 2026-12-27: the map is handled as in
[Gallean](https://gallean.org), rewritten in Rust (see `licenses/GALLEAN.md`). The map
itself stays this game's own 3D one, and the owner will remake the art in 3D from their
own models.

Decided by the project owner the same day: **a hero walks past an enemy freely**. In
Gallean passing beside one starts a battle by itself; that rule is not taken. And
**nobody walks over mountains**, which are 3D relief, not sprites. (`maps/plain` has been
flat since, so it has none for now.)

*Default* rules, to confirm or change (`src/game/world/path.rs`,
`src/game/world/turns.rs`, `src/game/world/screen.rs`):

- **Points** (the owner, 2026-12-30). A hero has 22 movement points a turn, skills and items
  adding to them. A step costs 2, straight or across a corner.
- **An attack** (the owner, 2026-12-30) takes half of all the points the hero has a turn, 11 of
  22, not half of those left; it takes the place of the step onto the foe's tile. With fewer
  left, but some, the hero attacks still and has none after (*default*, as in Gallean). So a
  rested hero can attack twice a turn.
- **Ground.** On a road or a bridge a step costs 1, through woods and hills 4, as in Gallean
  (*default*; the present map has none of them). Water and mountains are not walked.
- **Mountains** are where the relief rises: a tile standing 0.7 of a tile high on average,
  or rising 0.6 from its lowest point to its highest (`src/game/world/relief.rs`), and
  any ground they shut in. Lower foothills are walked as the plain around them, and a
  road over a mountain would be a pass.
- **The last step** begins while any points are left, whatever it costs. So that this
  does not give the rival the player's capital on the first day, no hero of its may start
  within eleven steps of it (the present map has no rival; a test checks the full map in
  `tests/data`).
- **Marks** (the owner, 2026-12-29: as in Gallean). A runic circle turns under the selected
  hero, and light glows about its figure: blue, grey once it has no points left, red for a
  foe's. A pale gold circle lies on what the pointer is over: a figure, a place, or with a
  hero selected any tile a way leads to. With a spell aimed it is violet. The foe about to
  be attacked glows red, in a red circle.
- **Reach.** The tiles the selected hero can still get to this turn are lit in pale blue, their
  edge uneven and glowing, as in Gallean.
- **The way** (the owner, 2026-12-29: as in Gallean) is a line of moving dashes from tile to
  tile, a diamond on each, to a circle at its end. Over each step stands a number: the
  movement points the way takes up to there, in all. What this turn's points reach is gold,
  or red for an attack; the rest is gray. The first click shows it, a second on the same
  tile sets off.
- **The fog of war** is black (the owner, 2026-12-29), on the map and the minimap alike:
  nothing of what has not been seen shows.
- **The capital.** With no hero selected a click on the player's own capital opens its
  screen, as in Gallean.
- **Stopping.** A click while the hero walks stops it on the next tile and gives back the
  points of the steps left out.
- **Goals.** Each hero keeps the goal it has not reached; selecting it shows the way
  again, and M walks on.
- **View.** It glides to where it is sent: by WASD or the arrows, a screen edge, a drag
  with the right button, the minimap, or to a hero selected by key. Q and E turn it, R and
  F tilt it, and a drag with the middle button does both; Home brings back the usual view.
- **The view goes along with whoever walks** (the owner, 2026-12-30): a hero sent off is kept
  in the middle until it stops, and so is the rival's hero while the player sees it.
  *Defaults:* the player moving the view by hand (keys, a screen edge, a drag, the minimap)
  is left alone until the next walk; turning, tilting and zooming go on together with it.
- **Zoom.** The farthest view shows some twenty tiles across the screen, as the owner set it
  (2026-12-29), whatever the window's size; a new game starts at it (*default*). The minimap
  shows the rest.
- **Tilt** (*default*): from straight above to beside the things on the ground (2°), asked
  for by the owner (2026-12-28) to see whether each model stands where it should. It is not
  saved with the game, and a battle keeps its own camera.
- **Keys.** Tab or N the next hero with something to do (with Shift the previous one),
  F1-F4 a hero by number, M walk on, G or Enter done with this hero, Ctrl+Enter end the
  turn, C the capital, B the spells, P the squad, Space held walks twice as fast.
- **+ and -** make the animations faster and slower, on the map and in a battle alike (the
  owner, 2026-12-30): how fast squads walk, the rival's too, and how fast blows, deaths and
  the pauses between turns pass. From half to four times as fast, by a tenth at a press (the
  owner); a key held goes on and on (*default*). A note tells which it is now, and the speed
  is kept in the settings file for the games to come. The windows, the wind and how those who
  merely stand breathe stay as they are, and what shows over the fighters passes at most twice
  as fast, to be read.
- **"End turn"** lights up once no hero has anything left to do.
- **Minimap**, top left: the lands and the fog as the player knows them, turning with the
  view. Gold marks are the player's, red the rival's, grey nobody's; diamonds are the
  capital, cities, mines and sources, triangles ruins, squares places to trade or train,
  dots heroes and finds. The frame is what the screen shows; a click or a drag moves the
  view.

## Updates

They work as in Gallean (the owner's wish, 2026-12-30: "make the updates as they are done in
Gallean"); before, a small button in the main menu's corner told of them.

- The game asks GitHub for the latest release as it starts. If that is newer, a window opens
  by itself over the main menu: which version there is and which one is played, a link to
  what is new (the release's page), **Update** and **Later**. Later means at the next start.
- The window shows the download with a bar, and Cancel (or Escape) stops it. While the files
  are replaced it cannot be closed. Then the game restarts by itself.
- What cannot be installed automatically (and any version, for a game run from its sources)
  is offered as **Download**, which opens the release's page.
- An update that was interrupted while the files were replaced is finished at the next start.
  What the player keeps in the game's folder and is not a part of the game stays.
- The main menu's bottom-right corner shows the version played.
- *Defaults*, unlike Gallean: a download is checked against its SHA-256 first; if a file
  cannot be replaced, all the others are put back.

## First scenario

- The current 48×48 map, `maps/plain`.
- Two players: the player as the Order of Dawn in the middle land, an AI rival as the
  Ash Forge in the burning land in the north.
- Each starts with a capital and a hero.
- Gold mines, mana sources and neutral guards stand on the map.
- **Victory:** capture the rival's capital. **Defeat:** lose your own.

## Still open

The new units: who they are, their factions, models and numbers, and what stands on
`maps/plain`. Fighters' numbers, items', potions' and scrolls' numbers, prices and pictures, the
treasures' contents and looks, the merchants' wares and looks, the spells' numbers and prices, the
neutral spells, the towers' spells and looks, the camps' mercenaries, prices and looks,
the training camps' prices and looks, the markets' rates, stock and looks, the ruins'
guards, riches and looks,
the casting rules and the Ash Forge's book, the
branches beyond the Aegis Knight's (and their
buildings and the fighters they add to the hiring), the rival's hiring and spending, who carries armor (besides a hero's Shield Wall), the
rival's goals and worths, more skills, the looks of the capital, mines, sources and cities, whether a
hero enters a city it has just taken, whether the computer proposes treaties or declares
war itself and how it weighs might, the spies' price and numbers and whose each of them
is, whether the computer uses spies, and the costs of the ground.
