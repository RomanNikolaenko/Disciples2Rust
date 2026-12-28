# Game design decisions

Decided by the project owner on 2026-12-14 (StepTree, group 2 "Рішення перед стартом").
They set what the next features build toward. Every number here is a starting value to
tune, and the names are working names that may change. Points marked *default* were
not asked about: they are small reversible choices to confirm when the feature lands.

The factions are this game's own. They are not the races of Disciples II, and no art,
name or text is copied from that game.

## Units

**The first units are out of the game and the map is cleared** (the project owner,
2026-12-27): new ones come in their place. Until then:

- No kind of unit exists (`KINDS` in `src/game/world/figure.rs`), the capital hires
  nobody (`src/game/world/hire.rs`) and has no building that opens a branch. Their models
  are deleted too, with every other one but the ground's plants (2026-12-28).
- `maps/plain` is its ground only, flat (see The ground): no figures, capital, mines,
  cities or any other place, and no bush. Plants grow on it since (see The ground).
- *Default:* the rules below stay in the code and wait for the new units. Where they name
  a Paladin, an Aegis Knight, the Ironbound Warlord and the others, or say what stands on
  `maps/plain`, they tell of the first units and the map as it was. The tests still play
  with both (`src/game/world/sample_kinds.rs`, `tests/data/plain_places.toml`).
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
`[[sites]]` of `assets/maps/plain/scenery.toml`):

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

- **Rounds.** Every living fighter acts once a round, in order of initiative, with a
  random spread of ±10%.
- **Reach of attacks:**
  - melee: the enemy's front row, or the back row once the front row is empty
    (*default:* a melee fighter in the back row strikes only once its own front row is
    empty);
  - ranged: any enemy;
  - magic: the whole enemy squad;
  - healing: one's own fighters.
- **Effects:** poison (damage every turn), paralysis (skips turns), armor (takes a share
  less damage).
- **Actions:** attack, defend (half damage until the fighter's next turn), wait, retreat.
- Fighters gain **experience** after a battle (see "Experience and trophies").
- All battle numbers live in one data file so that they can be tuned without code
  changes. *For now* they are in `src/game/world/figure.rs` (`FigureKind`).

### Battle defaults (2026-12-14, group 5)

*Default* starting values, set with the squad battle; confirm or change them:

| Kind | Health | Damage | Initiative | Reach |
| --- | --- | --- | --- | --- |
| Paladin, Aegis Knight, Ironbound Warlord, Knight | 100 | 18–28 (Knight 15–25) | 50 | melee |
| Gilded Aegis | 125 | 22–32 | 50 | melee |
| Stonebound Sentinel | 130 | 18–28 | 35 | melee |
| Crimson Harbinger | 80 | 10–16 | 40 | magic (the whole squad) |
| Underdark Blade Dancer | 100 | 18–28 | 60 | melee |
| Dragon | 300 | 30–45 | 35 | magic |

- No kind shoots yet; the ranged rule waits for the first archer.
- A unit that falls leaves its squad after the battle. A leader that falls while its
  squad wins (or retreats) gets back up with 1 health; a squad that falls whole is
  gone from the map.
- Wounds stay after a battle: only the Paladin's prayer heals, in battle (towns may
  heal later).
- A hero may use up a potion or a scroll instead of acting otherwise on its turn
  ("Item", since step 7.2, see "Potions and scrolls").

### Effects (2026-12-15, step 5.5)

The user's decisions: the existing fighters carry the effects for now; strengthening
means stronger blows. The rest is *default*:

| Who | What | Numbers |
| --- | --- | --- |
| Underdark Blade Dancer | its blades poison | 6 health as each of the struck fighter's next 3 turns begins |
| Stonebound Sentinel | its shield blow may paralyse | the struck fighter loses its next turn, 50% chance |
| Paladin | heals one wounded fighter of its squad (itself too) instead of striking | +30 health, never above whole |
| Ironbound Warlord | war cry instead of striking | its whole squad (itself too) strikes 25% harder for their next 2 turns |

- Levels scale poison and healing like damage (+10% a level); paralysis chance and the
  war cry do not.
- A new poison replaces the old one. Poison does not tick again on a turn back from a
  wait; a fighter it fells loses the turn, and the battle may end on it.
- A turn lost to paralysis counts as one of the war cry's turns; a wait does not.
- Nothing takes hold of a fighter that the blow fells. Effects end with the battle.
- The AI heals once one of its side is down to half health (the most wounded), raises
  a war cry when no one of its side is under one and at least two stand, else strikes.
- In battle the player clicks an enemy's card to attack, or one of their own cards
  (outlined green) to heal or raise the war cry. Cards tag poison (turns left),
  paralysis and the war cry.
- *Armor* (taking a share less damage) comes for now only from a hero's Shield Wall
  (see "Hero skills"); no fighter carries it of its own yet.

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

- The fighters left standing on a side share the worth of the foes that fell, rounded
  up; the fallen take nothing (a leader that gets back up too). Both sides gain, the AI's
  squads as well, and a retreat brings experience for the foes felled before it.
- Gold comes from a victory only: the player takes every enemy's gold. The rival's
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

*Default* skills and numbers, to confirm or change (`src/game/world/skills.rs`):

| Skill | Kind | What it does |
| --- | --- | --- |
| Toughness (Витривалість) | the hero | its health +15% |
| Might (Міць) | the hero | its blows and healing +15% |
| Swiftness (Стрімкість) | the squad in battle | everyone's initiative +10% |
| Shield Wall (Стіна щитів) | the squad in battle | everyone takes 10% less damage from blows |
| Pathfinder (Слідопит) | the map | +2 straight steps of movement each turn (100 points instead of 80) |
| Respite (Перепочинок) | the map | the hero and its squad regain 10% of their whole health as each of its side's turns begins |
| Mentor (Наставник) | experience and gold | the squad's fighters gain 20% more experience |
| Plunder (Здобич) | experience and gold | victories bring 25% more gold |

- The player chooses on the map once back from the battle, in a window with the three
  skills as cards; there is no putting it off (Esc still opens the exit dialog). Two
  levels at once give two choices one after the other. With fewer than three skills
  left, fewer are offered; with none left, a level brings no choice.
- The AI hero takes the first of its offer in this order: Toughness, Might, Shield
  Wall, Swiftness, Mentor, Respite, Pathfinder, Plunder (it does not walk the map yet).
- Toughness adds its health at once. Shield Wall's lessening comes after a defence
  halves a blow and does not touch poison. Experience and gold bonuses are rounded down.
- The squad screen lists the hero's skills under its leadership.
- Saves keep the skills and the choices still owed; a hero from an older save owes a
  choice for each level above the first.

## Capital and garrison

Decided by the project owner on 2026-12-15 (StepTree step 4.5): the player's capital
comes now, in its smallest form, so that fighters can be swapped between a squad and a
city. Its look and hiring wait for group 6 (its buildings came with step 6.4, see
"Capital buildings"); the rival's capital comes with the scenario.

- The capital stands on one tile of the middle land (`assets/maps/plain/scenery.toml`,
  `[capital]`) and keeps a **garrison**: a 2×3 grid like a squad's, with nobody leading
  it, so only its places limit it.
- When the player's hero ends a walk on the capital's tile, the capital's screen opens:
  the garrison on the left, the hero's squad on the right. While the hero stands there,
  "Squad" opens the same screen.
- A fighter moves the way it moves within a squad: click it, then a place in either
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

*Default* rules and numbers, to confirm or change (`src/game/world/buildings.rs`):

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

*Default* rules and numbers, to confirm or change (`src/game/world/hire.rs`):

- The Order of Dawn hires the **Aegis Knight for 80 gold**, the **Paladin for 200
  gold** and the **Spy for 150 gold** (see "Spies", step 9.4).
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

*Default* rules and numbers, to confirm or change (`src/game/world/items.rs`):

- Eight items, one boost each, for the hero alone (the squad's skills stay with
  skills):

  | Item | Slot | Gives |
  | --- | --- | --- |
  | Tempered Sword | weapon | damage and healing +15% |
  | Dawnsteel Blade | weapon | damage and healing +30% |
  | Riveted Hauberk | armor | health +15% |
  | Bastion Plate | armor | armor +15% (blows take 15% less) |
  | Wayfarer's Charm | amulet | movement +20 points (two straight steps) |
  | Quickening Locket | amulet | initiative +15% |
  | Seal of Command | amulet | leadership +1 |
  | Warding Stone | amulet | armor +10% |

  The same boost from two items adds up. Items add after skills (Toughness, then the
  items' health).
- The squad screen has "Equipment" beside "Close" for the hero it shows. The
  equipment screen lists the four places on the left and the bag on the right, six
  items a page ("Previous"/"Next"), with the hero's health, damage, initiative, armor
  and movement over them. A click on an item in the bag wears it (a free place of its
  slot, else the first; what was worn there goes into the bag where it lay); a click on
  a worn one takes it off into the bag's end. Items change at any time on the player's
  turn, from wherever the hero stands.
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
- Items have no pictures yet: the screens show their names and what they give.

## Potions and scrolls

Decided by the project owner on 2026-12-16 (StepTree step 7.2, potions and scrolls, and
the battle action "Item"):

- Potions and scrolls are used up once used. **Potions go to the user's own side**
  (healing, curing poison and paralysis, stronger blows or less damage for one fighter);
  **scrolls go to the enemy** (fire on one, a storm on all, a binding that costs one its
  next turn).
- **In battle only the hero uses them**, instead of its own move ("Item"). **On the
  map a healing potion can be drunk** for the hero or anyone in its squad, from the
  equipment screen.
- **An enemy hero uses its own** in battle; **the player's auto-battle does not**
  touch the player's.

*Default* rules and numbers, to confirm or change (`src/game/world/items.rs`,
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

- A scroll reaches any enemy, whatever the hero's reach; its damage is halved while the
  target defends and lessened by its armor, as a blow's. Using one is the hero's turn,
  and counts as one of its turns for what lasts on it (a potion it drinks itself lasts
  its next turns, as a war cry does).
- "Item" stands between "Wait" and "Retreat", working on the player's hero's turn while
  it carries any. It lists them over the button, a row per kind with how many and what
  it does (greyed when no one can take it now); a click on one outlines whom it can be
  used on (green on the player's side, orange on the enemy's) and a click on one of
  those uses it. A click on the row again, "Item" again or Esc puts it back. The hero's
  name for it rises over its head; a scroll plays the hero's swing.
- The enemy hero, first of these that applies: heals the most wounded of its side once
  one is down to half health; cures a poisoned or paralysed one; reads a storm once two
  enemies stand, fire on whom it is likeliest to fell, a binding on the enemy whose
  blows are hardest; drinks might, then a ward, on itself. Only then does it act as
  before.
- What a hero used up is gone, also from what a victory over it takes.
- On the equipment screen a click on a healing potion lists the hero and its squad in
  the places' stead, with their health; a click on a wounded one heals it (a click on
  the potion again puts it back). Other potions and scrolls are refused there: "It is
  used in battle only".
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
`[[treasures]]` and `[[bags]]` of `assets/maps/plain/scenery.toml`):

- A treasure's gold and mana go to the player's treasury, a bag's items into the bag of
  the hero that stepped there (worn items too: the equipment screen puts them on).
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

*Default* spells and numbers, to confirm or change (`src/game/world/spells.rs`):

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

- A city stands on one tile (`[[cities]]` in `assets/maps/plain/scenery.toml`) with a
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
`src/game/world/merchant_view.rs`, the prices in `src/game/world/items.rs`,
`[[merchants]]` of `assets/maps/plain/scenery.toml`):

- Every item has a price in gold. Weapons: Tempered Sword 150, Dawnsteel Blade 400.
  Armor: Riveted Hauberk 150, Bastion Plate 300. Amulets: Wayfarer's Charm 250,
  Quickening Locket 200, Seal of Command 350, Warding Stone 200. Potions: Healing
  Draught 50, Purifying Draught 40, Draught of Might 75, Stoneskin Draught 75. Scrolls:
  Scroll of Fire 100, Scroll of Storm 150, Scroll of Binding 120.
- A quarter is rounded down (a Draught of Might sells for 18).
- An item the merchant buys joins its wares at the full price, so it can be bought
  back; no gold comes of trading in a ring.
- A ware bought goes into the trading hero's bag, an item to wear too (the equipment
  screen puts it on). Only bag items are sold: worn ones come off on the equipment
  screen first. The bag has no limit, as everywhere.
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
`src/game/world/tower_view.rs`, the spells and prices in `src/game/world/spells.rs`,
`[[towers]]` of `assets/maps/plain/scenery.toml`):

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
`src/game/world/camp_view.rs`, `[[camps]]` of `assets/maps/plain/scenery.toml`):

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
`assets/maps/plain/scenery.toml`):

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
`src/game/world/market_view.rs`, `[[markets]]` of `assets/maps/plain/scenery.toml`):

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
`[[ruins]]` of `assets/maps/plain/scenery.toml`):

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
  (the attack costs a step, as the player's does). Once there it picks again while its
  points last; a goal too far for this turn is walked toward.
- **Stronger.** The hero fights three trial battles by the rules against what it would
  attack, unseen and changing nothing; it attacks if it wins more than half. Trials and
  real battles are the same rules: its hero uses its potions and scrolls, the defenders'
  hero none, and a battle unended after 2000 moves is nobody's.
- **What a battle out of sight leaves.** As a shown one: the fallen are gone, the living
  keep their wounds and the experience. The beaten hero's items go to the winner; a
  garrison takes none. A city whose garrison falls is the rival's; ruins whose guard
  falls are looted by it. The note "Залізний воєвода — Танцюрист клинків: перемагає
  Залізний воєвода" shows when the player sees the tile or the place was the player's.
- **The capital.** Its garrison fights with the armor of a level-5 city (25). The rival
  beating it, or walking into it with nobody in its garrison, takes the capital: the
  game is lost ("Вашу столицю захоплено.").
- **Victory** comes once no figure of the rival's is left; neutral guards need not be
  beaten. **Defeat**: the capital lost, or no figure of the player's left and no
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
  and those of sides at war. The ring under a selected hero at peace is gold, as for
  one's own.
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

- The Order of Dawn's capital hires it for **150 gold**. It has 60 health, a blow of
  10-16 and initiative 60, and looks like the plain knight until it has a look of its
  own.
- A click on someone else's hero, city or capital sends the spy up to it; next to it a
  window offers the three deeds. The spy pays for the way there, and a deed takes the
  rest of its turn; "Back" costs nothing more.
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
(see Plants), stones and roots as models wait.

| Land | Surface | What moves |
| --- | --- | --- |
| 1, green | thick low grass | |
| 2, burning | broad plates of dark stone, lava at the bottom of some cracks between them | the lava brightens and dims in spots |
| 3, dead | cracked mud, half-sunk dark roots, a few pale ones | mist creeps over it |
| 4, snow | drifts carved by the wind, small rocks breaking through | snow blows over it in gusts |
| 5, wild (neutral) | dry soil, pebbles, dead grass | |
| 6, autumn | orange and olive moss, flat gray stones, bare patches | |

- The green land's low grass is a model the owner chose, "Emerald Carpet" (CC0, see
  `assets/models/carpet/SOURCES.md`). The other surfaces are this game's own:
  `examples/make_land_surfaces.rs` makes them out of code and CC0 scans (`assets/textures/lands/SOURCES.md`). No picture of the original is used.
- They have real depth: stones and plates hide what is behind them and cast shadows,
  whichever way the view is turned (`shaders/ground.wgsl`).
- Grass is drawn on that ground rather than raised out of it: raised blades
  looked like combs of wax from close by (the owner's remark, 2026-12-27). Close up two
  fine textures sharpen the picture: blades on the grass, grain on soil and stone.
- Lava is dark first: few and narrow cracks, a pale yellow heart, through orange to a dull
  red rim, and no web of bright lines over the stones, which looked like a cartoon (the
  owner's remark, the same day).
- *Default:* motion is local and comes and goes, never a whole land at once.
- The ground stays sharp while the camera moves (the owner's wish, 2026-12-27): the last
  sharp picture moves with it until the next is ready, see Cache in `shaders/ground.wgsl`.
- *Default:* the lands lie in two rows of three: snow, green, autumn; dead, wild, burning.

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
The owner accepted that wind, and asked for the first grass and flowers of this game's own
to go: the flowers the shader drew are gone from every land and the green tufts painted on
the wild one too. The low grass painted between the tufts of the lawn gave way to a model the
owner chose, "Emerald Carpet": its thick bottom is the ground. Its longer blades (about 5000
triangles a tile from close by, fewer from afar), which move a little in the wind, are made
but stand nowhere for now.

*Default* choices, to confirm or change (`[[kinds]]` and `[[rules]]` of
`assets/maps/plain/scenery.toml`):

- Tall grass, daisies and a few dry stalks grow in patches on the green land, olive tufts and a few stalks on
  the wild one, golden stalks on the autumn one. Snow, dead and burning lands have none.
- They only decorate: nobody is stopped or hidden by them.
- A land brings its own: when tiles change hands, the plants and their shadows come and go
  with the ground.
- Their colors are toned to the ground they grow on; the models themselves are not changed.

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

- **Ground.** A straight step costs 10 points over plains, fields and villages, 5 on a
  road or a bridge, 20 through woods and hills; a diagonal one 1.4 times as much. Water
  and mountains are not walked.
- **Mountains** are where the relief rises: a tile standing 0.7 of a tile high on average,
  or rising 0.6 from its lowest point to its highest (`src/game/world/relief.rs`), and
  any ground they shut in. Lower foothills are walked as the plain around them, and a
  road over a mountain would be a pass.
- **The last step** begins while any points are left, whatever it costs. So that this
  does not give the rival the player's capital on the first day, its warlord starts a
  tile further west on `maps/plain`.
- **Reach.** The tiles the selected hero can still get to this turn are lit and edged in
  gold.
- **The way** is a line of moving dashes to a ring at its end, red for an attack. A way
  longer than this turn has a numbered diamond where each turn ends. The first click
  shows it, a second on the same tile sets off.
- **Stopping.** A click while the hero walks stops it on the next tile and gives back the
  points of the steps left out.
- **Goals.** Each hero keeps the goal it has not reached; selecting it shows the way
  again, and M walks on.
- **View.** It glides to where it is sent: by WASD or the arrows, a screen edge, a drag
  with the right button, the minimap, or to a hero selected by key. Q and E turn it.
- **Keys.** Tab or N the next hero with something to do (with Shift the previous one),
  F1-F4 a hero by number, M walk on, G or Enter done with this hero, Ctrl+Enter end the
  turn, C the capital, B the spells, P the squad, Space held walks twice as fast.
- **"End turn"** lights up once no hero has anything left to do.
- **Minimap**, top left: the lands and the fog as the player knows them, turning with the
  view. Gold marks are the player's, red the rival's, grey nobody's; diamonds are the
  capital, cities, mines and sources, triangles ruins, squares places to trade or train,
  dots heroes and finds. The frame is what the screen shows; a click or a drag moves the
  view.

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
war itself and how it weighs might, the spy's price, numbers and look and whether the
computer uses spies, and the costs of the ground.
