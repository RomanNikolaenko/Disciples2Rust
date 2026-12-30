//! Interface languages and the menu translations.
//!
//! The English text doubles as the translation key: `language.tr("Apply")`. A missing
//! translation falls back to English; tests list the texts that must have one. The names
//! of items, spells, units and the like stand with their translations in the data files
//! (see [`super::world::data`]). Language
//! names are always shown in their own language; setting names ("Anti-Aliasing",
//! "V-Sync", ...) and proper names (credits) are never translated.

use serde::{Deserialize, Serialize};

use super::settings::{AnimationSpeed, OptionValue};
use super::update::Version;
use super::world::battle::{Affliction, Aid, Drain, Effect, Ill, Reach};
use super::world::data;
use super::world::economy::{Mana, Treasury};
use super::world::items::Boost;
use super::world::path;
use super::world::spells::{Cast, SpellEffect};

/// The interface font (Inter) and the one of the gothic windows (Alegreya), relative to
/// the assets directory: regular and bold of each. Both are under the SIL Open Font
/// License (`assets/fonts/*-LICENSE.txt`) and must cover every language's text (tested
/// below).
pub const UI_FONTS: [&str; 4] = [
    "fonts/Inter-Regular.ttf",
    "fonts/Inter-Bold.ttf",
    "fonts/Alegreya-Regular.ttf",
    "fonts/Alegreya-Bold.ttf",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    English,
    Ukrainian,
}

impl OptionValue for Language {
    const ALL: &'static [Self] = &[Self::English, Self::Ukrainian];

    fn label(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Ukrainian => "Українська",
        }
    }
}

impl Language {
    /// `english` in this language.
    pub fn tr(self, english: &'static str) -> &'static str {
        match self {
            Self::English => english,
            Self::Ukrainian => ukrainian(english)
                .or_else(|| data::ukrainian(english))
                .unwrap_or(english),
        }
    }

    /// The update window: a newer version than the one played.
    pub fn new_version(self, version: Version) -> String {
        match self {
            Self::English => format!("New version {version} is available."),
            Self::Ukrainian => format!("Доступна нова версія {version}."),
        }
    }

    /// The update window's second line: the version played.
    pub fn playing_version(self, version: Version) -> String {
        match self {
            Self::English => format!("You are playing version {version}."),
            Self::Ukrainian => format!("Ви граєте у версію {version}."),
        }
    }

    pub fn downloading_version(self, version: Version, percent: u32) -> String {
        match self {
            Self::English => format!("Downloading version {version}: {percent}%"),
            Self::Ukrainian => format!("Завантаження версії {version}: {percent}%"),
        }
    }

    pub fn installing_version(self, version: Version) -> String {
        match self {
            Self::English => format!("Installing version {version}…"),
            Self::Ukrainian => format!("Встановлення версії {version}…"),
        }
    }

    pub fn update_failed(self, version: Version) -> String {
        match self {
            Self::English => format!("Version {version} could not be installed automatically."),
            Self::Ukrainian => format!("Версію {version} не вдалося встановити автоматично."),
        }
    }

    /// The world map's day counter (from 1): "Day 3".
    pub fn day(self, number: u32) -> String {
        match self {
            Self::English => format!("Day {number}"),
            Self::Ukrainian => format!("День {number}"),
        }
    }

    /// The day counter of a game for two at one computer, with the side whose turn it
    /// is: "Day 3 · The Ash Forge".
    pub fn day_of(self, number: u32, side: &str) -> String {
        format!("{} · {side}", self.day(number))
    }

    /// How fast the animations go now: "Speed ×1.5".
    pub fn animation_speed(self, speed: AnimationSpeed) -> String {
        let factor = speed.factor();
        match self {
            Self::English => format!("Speed ×{factor}"),
            Self::Ukrainian => format!("Швидкість ×{factor}").replace('.', ","),
        }
    }

    /// How the two sides stand, from `stance` ("Peace with the Ash Forge", already in
    /// this language) and the day it began (0: at the start): "Peace with the Ash Forge
    /// since day 4."
    pub fn stance_since(self, stance: &str, since: u32) -> String {
        match (self, since) {
            (_, 0) => format!("{stance}."),
            (Self::English, _) => format!("{stance} since day {since}."),
            (Self::Ukrainian, _) => format!("{stance} триває з дня {since}."),
        }
    }

    /// An attack refused by a treaty, `stance` as in [`Self::stance_since`]: "Peace with
    /// the Ash Forge: no attacks."
    pub fn no_attacks(self, stance: &str) -> String {
        match self {
            Self::English => format!("{stance}: no attacks."),
            Self::Ukrainian => format!("{stance}: нападати не можна."),
        }
    }

    /// The spy's window over its mark (`mark` already in this language): "Ironbound
    /// Warlord: stealing and poison work 7 times in 10."
    pub fn spy_mark(self, mark: &str, in_ten: u64) -> String {
        match self {
            Self::English => format!("{mark}: stealing and poison work {in_ten} times in 10."),
            Self::Ukrainian => format!("{mark}: крадіжка й отрута вдаються {in_ten} разів із 10."),
        }
    }

    /// A theft done: "The spy stole 84 gold from the Ash Forge." (`side` 0 the Order of
    /// Dawn, 1 the Ash Forge); with nothing to take, that the treasury is empty.
    pub fn spy_stole(self, gold: u32, side: usize) -> String {
        const FROM: [[&str; 2]; 2] = [
            ["the Order of Dawn", "Ордену Світанку"],
            ["the Ash Forge", "Кузні Попелу"],
        ];
        let [english, ukrainian] = FROM[side.min(1)];
        match (self, gold) {
            (Self::English, 0) => format!("The spy found no gold in the treasury of {english}."),
            (Self::Ukrainian, 0) => format!("Шпигун не знайшов золота в скарбниці {ukrainian}."),
            (Self::English, _) => format!("The spy stole {gold} gold from {english}."),
            (Self::Ukrainian, _) => format!("Шпигун викрав {gold} золота в {ukrainian}."),
        }
    }

    /// A poisoning done: "The spy poisoned the squad: −87 health." (or the garrison).
    pub fn spy_poisoned(self, lost: u32, garrison: bool) -> String {
        match (self, garrison) {
            (Self::English, false) => format!("The spy poisoned the squad: −{lost} health."),
            (Self::English, true) => format!("The spy poisoned the garrison: −{lost} health."),
            (Self::Ukrainian, false) => format!("Шпигун отруїв загін: −{lost} здоров'я."),
            (Self::Ukrainian, true) => format!("Шпигун отруїв гарнізон: −{lost} здоров'я."),
        }
    }

    /// A figure's movement points: "Movement points: 50 / 80".
    pub fn moves(self, left: u32, per_turn: u32) -> String {
        match self {
            Self::English => format!("Movement points: {left} / {per_turn}"),
            Self::Ukrainian => format!("Очки руху: {left} / {per_turn}"),
        }
    }

    /// A saved game's name: "Autosave" for `None`, else "Save 3".
    pub fn save_name(self, number: Option<u32>) -> String {
        match (self, number) {
            (Self::English, None) => "Autosave".to_owned(),
            (Self::Ukrainian, None) => "Автозбереження".to_owned(),
            (Self::English, Some(number)) => format!("Save {number}"),
            (Self::Ukrainian, Some(number)) => format!("Збереження {number}"),
        }
    }

    /// How long ago something happened, roughly: "just now", "5 min ago", "2 h ago",
    /// "3 days ago".
    pub fn ago(self, seconds: u64) -> String {
        let (minutes, hours, days) = (seconds / 60, seconds / 3600, seconds / 86_400);
        match self {
            Self::English if minutes == 0 => "just now".to_owned(),
            Self::English if hours == 0 => format!("{minutes} min ago"),
            Self::English if days == 0 => format!("{hours} h ago"),
            Self::English if days == 1 => "1 day ago".to_owned(),
            Self::English => format!("{days} days ago"),
            Self::Ukrainian if minutes == 0 => "щойно".to_owned(),
            Self::Ukrainian if hours == 0 => format!("{minutes} хв тому"),
            Self::Ukrainian if days == 0 => format!("{hours} год тому"),
            Self::Ukrainian => format!("{days} дн. тому"),
        }
    }

    /// A squad's leadership taken up and the most: "Leadership 2 / 3".
    pub fn leadership(self, used: u32, most: u32) -> String {
        match self {
            Self::English => format!("Leadership {used} / {most}"),
            Self::Ukrainian => format!("Лідерство {used} / {most}"),
        }
    }

    /// A garrison's places taken and open: "Garrison · places 2 / 3".
    pub fn garrison(self, used: u32, places: u32) -> String {
        match self {
            Self::English => format!("Garrison · places {used} / {places}"),
            Self::Ukrainian => format!("Гарнізон · місця {used} / {places}"),
        }
    }

    /// A city's sign on the map: "City · level 2".
    pub fn city(self, level: u32) -> String {
        match self {
            Self::English => format!("City · level {level}"),
            Self::Ukrainian => format!("Місто · рівень {level}"),
        }
    }

    /// What a keep gives: its level (none for the capital), the gold it brings each
    /// turn, the share of health its fighters regain each turn and the armor its
    /// defenders gain (the last two left out when nothing): "Level 2 · +50 gold a turn
    /// · heals 20% · guard +10".
    pub fn city_perks(self, level: Option<u32>, gold: u32, heal: u32, guard: u32) -> String {
        let english = matches!(self, Self::English);
        let mut parts = Vec::new();
        if let Some(level) = level {
            parts.push(if english {
                format!("Level {level}")
            } else {
                format!("Рівень {level}")
            });
        }
        if gold > 0 {
            parts.push(if english {
                format!("+{gold} gold a turn")
            } else {
                format!("+{gold} золота щоходу")
            });
        }
        if heal > 0 {
            parts.push(if english {
                format!("heals {heal}%")
            } else {
                format!("лікує {heal}%")
            });
        }
        if guard > 0 {
            parts.push(if english {
                format!("guard +{guard}")
            } else {
                format!("захист +{guard}")
            });
        }
        parts.join(" · ")
    }

    /// The price of a city's next level: "Level 3 costs 400 gold".
    pub fn upgrade_price(self, level: u32, price: u32) -> String {
        match self {
            Self::English => format!("Level {level} costs {price} gold"),
            Self::Ukrainian => format!("Рівень {level} коштує {price} золота"),
        }
    }

    /// The gold taken in a battle: "Trophies: 140 gold".
    pub fn trophies(self, gold: u32) -> String {
        match self {
            Self::English => format!("Trophies: {gold} gold"),
            Self::Ukrainian => format!("Трофеї: {gold} золота"),
        }
    }

    /// What a treasure gave: "Treasure: +150 gold · Dawn mana +15" (the amounts it
    /// holds, gold first).
    pub fn riches_found(self, riches: Treasury) -> String {
        let mut parts = Vec::new();
        if riches.gold > 0 {
            parts.push(self.gold_gained(riches.gold));
        }
        for kind in Mana::ALL {
            let amount = riches.mana(kind);
            if amount > 0 {
                parts.push(format!("{} +{amount}", self.tr(kind.name())));
            }
        }
        format!("{}: {}", self.tr("Treasure"), parts.join(" · "))
    }

    /// What a bag of goods gave (the items' names already in this language), the first
    /// four by name: "Bag of goods: Warding Stone, Healing Draught".
    pub fn goods_found(self, names: &[&str]) -> String {
        format!("{}: {}", self.tr("Bag of goods"), self.listed(names))
    }

    /// What looted ruins gave (the items' names already in this language), the first
    /// four items by name: "Ruins: +250 gold · Seal of Command, Scroll of Storm".
    pub fn ruins_looted(self, gold: u32, names: &[&str]) -> String {
        let mut parts = Vec::new();
        if gold > 0 {
            parts.push(self.gold_gained(gold));
        }
        if !names.is_empty() {
            parts.push(self.listed(names));
        }
        format!("{}: {}", self.tr("Ruins"), parts.join(" · "))
    }

    /// How a battle the rival fought out of sight ended (names already in this
    /// language): "Ironbound Warlord — Garrison: Ironbound Warlord wins", or with no
    /// winner "… : nobody wins".
    pub fn battle_told(self, attacker: &str, defender: &str, winner: Option<&str>) -> String {
        match (self, winner) {
            (Self::English, Some(winner)) => format!("{attacker} — {defender}: {winner} wins"),
            (Self::English, None) => format!("{attacker} — {defender}: nobody wins"),
            (Self::Ukrainian, Some(winner)) => {
                format!("{attacker} — {defender}: перемагає {winner}")
            }
            (Self::Ukrainian, None) => format!("{attacker} — {defender}: нічия"),
        }
    }

    /// Gold coming in: "+150 gold".
    fn gold_gained(self, gold: u32) -> String {
        match self {
            Self::English => format!("+{gold} gold"),
            Self::Ukrainian => format!("+{gold} золота"),
        }
    }

    /// Items' names (already in this language), the first four, then how many more:
    /// "A, B, C, D and 2 more".
    fn listed(self, names: &[&str]) -> String {
        const NAMED: usize = 4;
        let listed = names[..names.len().min(NAMED)].join(", ");
        match (self, names.len().saturating_sub(NAMED)) {
            (_, 0) => listed,
            (Self::English, more) => format!("{listed} and {more} more"),
            (Self::Ukrainian, more) => format!("{listed} і ще {more}"),
        }
    }

    /// The experience a battle gave to the one who took the `least` and to the one who took
    /// the `most`: "Experience: +50 to each who lived", "Experience: from +12 to +50".
    pub fn experience_gained(self, [least, most]: [u32; 2]) -> String {
        match self {
            Self::English if least == most => format!("Experience: +{most} to each who lived"),
            Self::English => format!("Experience: from +{least} to +{most}"),
            Self::Ukrainian if least == most => format!("Досвід: +{most} кожному, хто вцілів"),
            Self::Ukrainian => format!("Досвід: від +{least} до +{most}"),
        }
    }

    /// A fighter grew a level: "Paladin: level 2" (`name` already translated).
    /// A fighter whose full bar waits for the capital's `building` (both names already
    /// in this language).
    pub fn waits_for(self, name: &str, building: &str) -> String {
        match self {
            Self::English => format!("{name} waits for the {building}"),
            Self::Ukrainian => format!("{name} чекає: потрібна будівля «{building}»"),
        }
    }

    /// An amount of gold: "150 gold".
    pub fn gold_amount(self, amount: u32) -> String {
        match self {
            Self::English => format!("{amount} gold"),
            Self::Ukrainian => format!("{amount} золота"),
        }
    }

    /// What a merchant pays for an item (`price` already in this language): "sell for
    /// 50 gold".
    pub fn sale(self, price: &str) -> String {
        match self {
            Self::English => format!("sell for {price}"),
            Self::Ukrainian => format!("продати за {price}"),
        }
    }

    /// A deal made at a merchant's (`item` and `price` already in this language):
    /// "Bought: Tempered Sword for 150 gold", "Sold: Warding Stone for 50 gold".
    pub fn deal(self, bought: bool, item: &str, price: &str) -> String {
        match (self, bought) {
            (Self::English, true) => format!("Bought: {item} for {price}"),
            (Self::English, false) => format!("Sold: {item} for {price}"),
            (Self::Ukrainian, true) => format!("Куплено: {item} за {price}"),
            (Self::Ukrainian, false) => format!("Продано: {item} за {price}"),
        }
    }

    /// A spell bought at a wizard's tower (`spell` and `price` already in this
    /// language): "Learned: Hailstorm for 350 gold".
    pub fn bought_spell(self, spell: &str, price: &str) -> String {
        match self {
            Self::English => format!("Learned: {spell} for {price}"),
            Self::Ukrainian => format!("Вивчено: {spell} за {price}"),
        }
    }

    /// A mercenary hired at a camp (`name` and `price` already in this language):
    /// "Hired: Blade Dancer for 185 gold".
    pub fn hired_mercenary(self, name: &str, price: &str) -> String {
        match self {
            Self::English => format!("Hired: {name} for {price}"),
            Self::Ukrainian => format!("Найнято: {name} за {price}"),
        }
    }

    /// What a lesson at a training camp gives (`into` already in this language, see
    /// [`Self::level`]): "+110 experience → level 2".
    pub fn lesson(self, points: u32, into: &str) -> String {
        match self {
            Self::English => format!("+{points} experience → {into}"),
            Self::Ukrainian => format!("+{points} досвіду → {into}"),
        }
    }

    /// A level a fighter grows to: "level 2".
    pub fn level(self, level: u32) -> String {
        match self {
            Self::English => format!("level {level}"),
            Self::Ukrainian => format!("рівень {level}"),
        }
    }

    /// A lesson had at a training camp (`name`, `into` and `price` already in this
    /// language): "Trained: Aegis Knight → Gilded Aegis for 70 gold".
    pub fn trained(self, name: &str, into: &str, price: &str) -> String {
        match self {
            Self::English => format!("Trained: {name} → {into} for {price}"),
            Self::Ukrainian => format!("Навчено: {name} → {into} за {price}"),
        }
    }

    /// What a click at a market trades (`mana` from [`Self::mana_amount`]): "Buy 10
    /// Dawn mana", "Sell 4 Ash mana".
    pub fn market_deal(self, buy: bool, mana: &str) -> String {
        match (self, buy) {
            (Self::English, true) => format!("Buy {mana}"),
            (Self::English, false) => format!("Sell {mana}"),
            (Self::Ukrainian, true) => format!("Купити {mana}"),
            (Self::Ukrainian, false) => format!("Продати {mana}"),
        }
    }

    /// A market's rate for a unit of mana, with its stock (`buy`) or the treasury's
    /// mana (a sale): "10 gold a unit · 40 in stock", "5 gold a unit · you have 25".
    pub fn market_rate(self, rate: u32, buy: bool, have: u32) -> String {
        match (self, buy) {
            (Self::English, true) => format!("{rate} gold a unit · {have} in stock"),
            (Self::English, false) => format!("{rate} gold a unit · you have {have}"),
            (Self::Ukrainian, true) => format!("{rate} золота за одиницю · у запасі {have}"),
            (Self::Ukrainian, false) => format!("{rate} золота за одиницю · у вас {have}"),
        }
    }

    /// The day a market's new stock comes: "New stock on day 8".
    pub fn new_stock(self, day: u32) -> String {
        match self {
            Self::English => format!("New stock on day {day}"),
            Self::Ukrainian => format!("Новий запас на {day}-й день"),
        }
    }

    /// A mercenary's name (already in this language) and level: "Blade Dancer ·
    /// level 2".
    pub fn mercenary(self, name: &str, level: u32) -> String {
        match self {
            Self::English => format!("{name} · level {level}"),
            Self::Ukrainian => format!("{name} · рівень {level}"),
        }
    }

    /// A camp's header: the hero's leadership taken up and the most, and the day new
    /// mercenaries come: "Leadership 2 / 3 · New mercenaries on day 8".
    pub fn camp_squad(self, used: u32, most: u32, next_week: u32) -> String {
        let leadership = self.leadership(used, most);
        match self {
            Self::English => format!("{leadership} · New mercenaries on day {next_week}"),
            Self::Ukrainian => format!("{leadership} · Нові найманці на {next_week}-й день"),
        }
    }

    /// Whom a fighter's blows reach: "Melee", "Ranged", "Magic on the whole squad".
    pub fn reach(self, reach: Reach) -> &'static str {
        match (self, reach) {
            (Self::English, Reach::Melee) => "Melee",
            (Self::English, Reach::Ranged) => "Ranged",
            (Self::English, Reach::Magic) => "Magic on the whole squad",
            (Self::Ukrainian, Reach::Melee) => "Ближній бій",
            (Self::Ukrainian, Reach::Ranged) => "Дальній бій",
            (Self::Ukrainian, Reach::Magic) => "Магія по всьому загону",
        }
    }

    /// What a building costs.
    pub fn building_price(self, price: u32) -> String {
        match self {
            Self::English => format!("Costs {price} gold"),
            Self::Ukrainian => format!("Коштує {price} золота"),
        }
    }

    /// What a building of the spells opens: "Spells of level 2".
    pub fn spells_of_level(self, level: u32) -> String {
        match self {
            Self::English => format!("Spells of level {level}"),
            Self::Ukrainian => format!("Заклинання {level}-го рівня"),
        }
    }

    /// An amount of mana: "20 Dawn mana", "20 мани Світанку".
    pub fn mana_amount(self, kind: Mana, amount: u32) -> String {
        match (self, kind) {
            (Self::English, _) => format!("{amount} {}", kind.name()),
            (Self::Ukrainian, Mana::Dawn) => format!("{amount} мани Світанку"),
            (Self::Ukrainian, Mana::Ash) => format!("{amount} мани Попелу"),
        }
    }

    /// What learning a spell costs (`price` from [`Self::mana_amount`]).
    pub fn learning_price(self, price: &str) -> String {
        match self {
            Self::English => format!("Learning costs {price}"),
            Self::Ukrainian => format!("Вивчення: {price}"),
        }
    }

    /// A spell's level and what a cast of it costs: "Level 1 · A cast: 10 Dawn mana".
    pub fn spell_info(self, level: u32, kind: Mana, cast: u32) -> String {
        let price = self.mana_amount(kind, cast);
        match self {
            Self::English => format!("Level {level} · A cast: {price}"),
            Self::Ukrainian => format!("Рівень {level} · Чари: {price}"),
        }
    }

    /// What a spell does once cast: "25 damage to each fighter of an enemy squad".
    pub fn spell_effect(self, effect: SpellEffect) -> String {
        let english = self == Self::English;
        match effect {
            SpellEffect::Strike(damage) if english => {
                format!("{damage} damage to each fighter of an enemy squad")
            }
            SpellEffect::Strike(damage) => format!("{damage} шкоди кожному бійцю ворожого загону"),
            SpellEffect::Mend(health) if english => {
                format!("Each fighter of your squad +{health} health")
            }
            SpellEffect::Mend(health) => format!("Кожному бійцю вашого загону +{health} здоров'я"),
            SpellEffect::Ward(percent) if english => {
                format!("Your squad: −{percent}% damage until your next turn")
            }
            SpellEffect::Ward(percent) => {
                format!("Ваш загін: −{percent}% шкоди до наступного ходу")
            }
            SpellEffect::Reveal(radius) if english => {
                format!("Lifts the fog of war {radius} tiles around")
            }
            SpellEffect::Reveal(radius) => {
                let word = match (radius % 10, radius % 100) {
                    (1, tens) if tens != 11 => "клітинку",
                    (2..=4, tens) if !(12..=14).contains(&tens) => "клітинки",
                    _ => "клітинок",
                };
                format!("Розсіює туман війни на {radius} {word} довкола")
            }
        }
    }

    /// Over the map while a spell is aimed (`name` and `prompt` already in this
    /// language): "Sunlance: Choose an enemy squad · Esc to cancel".
    pub fn cast_hint(self, name: &str, prompt: &str) -> String {
        match self {
            Self::English => format!("{name}: {prompt} · Esc to cancel"),
            Self::Ukrainian => format!("{name}: {prompt} · Esc — скасувати"),
        }
    }

    /// What a cast did (`name` already in this language): "Sunlance: the enemy squad
    /// lost 75 health".
    pub fn cast_result(self, name: &str, cast: Cast) -> String {
        let english = self == Self::English;
        match cast {
            Cast::Struck(lost) if english => format!("{name}: the enemy squad lost {lost} health"),
            Cast::Struck(lost) => format!("{name}: ворожий загін втратив {lost} здоров'я"),
            Cast::Mended(healed) if english => {
                format!("{name}: your squad regained {healed} health")
            }
            Cast::Mended(healed) => format!("{name}: ваш загін відновив {healed} здоров'я"),
            Cast::Warded(percent) if english => {
                format!("{name}: your squad takes {percent}% less damage until your next turn")
            }
            Cast::Warded(percent) => {
                format!("{name}: ваш загін отримує на {percent}% менше шкоди до наступного ходу")
            }
            Cast::Revealed if english => format!("{name}: the fog lifts"),
            Cast::Revealed => format!("{name}: туман розвіявся"),
        }
    }

    /// A kind for hire: its health and the damage of its blows, at the first level.
    pub fn fighter_stats(self, health: u32, [low, high]: [u32; 2]) -> String {
        match self {
            Self::English => format!("Health {health} · Damage {low}–{high}"),
            Self::Ukrainian => format!("Здоров'я {health} · Шкода {low}–{high}"),
        }
    }

    /// The items a battle took (their names already in this language), the first three
    /// by name: "Items: Tempered Sword, Warding Stone"; empty if none.
    pub fn items_taken(self, names: &[&str]) -> String {
        const NAMED: usize = 3;
        if names.is_empty() {
            return String::new();
        }
        let listed = names[..names.len().min(NAMED)].join(", ");
        let more = names.len().saturating_sub(NAMED);
        match (self, more) {
            (Self::English, 0) => format!("Items: {listed}"),
            (Self::English, _) => format!("Items: {listed} and {more} more"),
            (Self::Ukrainian, 0) => format!("Предмети: {listed}"),
            (Self::Ukrainian, _) => format!("Предмети: {listed} і ще {more}"),
        }
    }

    /// What a worn item gives: "Damage +15%", "Movement points +20".
    pub fn boost(self, boost: Boost) -> String {
        let english = self == Self::English;
        match boost {
            Boost::Strength(percent) if english => format!("Damage +{percent}%"),
            Boost::Strength(percent) => format!("Шкода +{percent}%"),
            Boost::Health(percent) if english => format!("Health +{percent}%"),
            Boost::Health(percent) => format!("Здоров'я +{percent}%"),
            Boost::Armor(percent) if english => format!("Armor +{percent}%"),
            Boost::Armor(percent) => format!("Броня +{percent}%"),
            Boost::Initiative(percent) if english => format!("Initiative +{percent}%"),
            Boost::Initiative(percent) => format!("Ініціатива +{percent}%"),
            Boost::Steps(steps) if english => {
                format!("Movement points +{}", steps * path::STEP)
            }
            Boost::Steps(steps) => format!("Очки руху +{}", steps * path::STEP),
            Boost::Leadership(more) if english => format!("Leadership +{more}"),
            Boost::Leadership(more) => format!("Лідерство +{more}"),
        }
    }

    /// What a potion or a scroll does: "Heals 50", "45 damage to an enemy".
    pub fn effect(self, effect: Effect) -> String {
        let english = self == Self::English;
        match effect {
            Effect::Heal(amount) if english => format!("Heals {amount}"),
            Effect::Heal(amount) => format!("Лікує {amount}"),
            Effect::Cleanse if english => "Cures poison and paralysis".to_owned(),
            Effect::Cleanse => "Зцілює від отрути й паралічу".to_owned(),
            Effect::Might(lasting) if english => format!(
                "Blows +{}% for {}",
                lasting.amount,
                self.turns(lasting.turns)
            ),
            Effect::Might(lasting) => format!(
                "Удари +{}% на {}",
                lasting.amount,
                self.turns(lasting.turns)
            ),
            Effect::Ward(lasting) if english => format!(
                "Damage taken −{}% for {}",
                lasting.amount,
                self.turns(lasting.turns)
            ),
            Effect::Ward(lasting) => format!(
                "Отримана шкода −{}% на {}",
                lasting.amount,
                self.turns(lasting.turns)
            ),
            Effect::Fire(damage) if english => format!("{damage} damage to an enemy"),
            Effect::Fire(damage) => format!("{damage} шкоди одному ворогу"),
            Effect::Storm(damage) if english => format!("{damage} damage to every enemy"),
            Effect::Storm(damage) => format!("{damage} шкоди кожному ворогу"),
            Effect::Bind if english => "An enemy loses its next turn".to_owned(),
            Effect::Bind => "Ворог пропускає наступний хід".to_owned(),
        }
    }

    /// What a blow leaves on whom it hits, named `name` in this language, and how often:
    /// "Poison: 6 health a turn, 2–4 turns (93%)".
    pub fn affliction(self, name: &str, affliction: &Affliction, chance: u32) -> String {
        let english = self == Self::English;
        let power = affliction.power;
        let what = match affliction.kind {
            Ill::Poison | Ill::Frostbite | Ill::Blister if english => {
                Some(format!("{power} health a turn"))
            }
            Ill::Poison | Ill::Frostbite | Ill::Blister => Some(format!("{power} здоров'я за хід")),
            Ill::Weaken if english => Some(format!("blows −{power}%")),
            Ill::Weaken => Some(format!("удари −{power}%")),
            Ill::Slow if english => Some(format!("initiative −{power}%")),
            Ill::Slow => Some(format!("ініціатива −{power}%")),
            Ill::Shatter if english => Some(format!("−{power}% till the battle's end")),
            Ill::Shatter => Some(format!("−{power}% до кінця бою")),
            Ill::Paralysis | Ill::Petrify | Ill::Fear => None,
        };
        let [least, most] = affliction.turns;
        let lasts = match affliction.kind {
            // These two last as long as the battle does.
            Ill::Shatter | Ill::Fear => None,
            _ if least < most => Some(format!("{least}–{}", self.turns(most))),
            _ => Some(self.turns(most)),
        };
        let told: Vec<String> = what.into_iter().chain(lasts).collect();
        let colon = if told.is_empty() { "" } else { ": " };
        let mut text = format!("{name}{colon}{}", told.join(", "));
        if chance < 100 {
            text += &format!(" ({chance}%)");
        }
        text
    }

    /// What a fighter's blows give it.
    pub fn drain(self, drain: Drain) -> String {
        let percent = drain.percent;
        match (self, drain.shared) {
            (Self::English, false) => format!("{percent}% of its damage as health"),
            (Self::English, true) => {
                format!("{percent}% of its damage as health, for its side too")
            }
            (Self::Ukrainian, false) => format!("{percent}% шкоди стає його здоров'ям"),
            (Self::Ukrainian, true) => format!("{percent}% шкоди — собі, зайве — своїм"),
        }
    }

    /// What a fighter may do for its side (`against`: what it wards against, in this
    /// language).
    pub fn aid(self, aid: Aid, against: &str) -> String {
        let english = self == Self::English;
        match aid {
            Aid::Heal(amount) if english => format!("Heals one by {amount}"),
            Aid::Heal(amount) => format!("Лікує одного на {amount}"),
            Aid::HealAll(amount) if english => format!("Heals everyone by {amount}"),
            Aid::HealAll(amount) => format!("Лікує всіх на {amount}"),
            Aid::Cure if english => "Rids one of poison, paralysis and the like".to_owned(),
            Aid::Cure => "Знімає отруту, параліч і подібне".to_owned(),
            Aid::Revive(share) if english => format!("Raises a fallen one with {share}% health"),
            Aid::Revive(share) => format!("Підіймає полеглого: {share}% здоров'я"),
            Aid::WarCry { percent, turns } if english => {
                format!("The side's blows +{percent}% for {}", self.turns(turns))
            }
            Aid::WarCry { percent, turns } => {
                format!("Удари своїх +{percent}% на {}", self.turns(turns))
            }
            Aid::Urge if english => "Lets another one act at once".to_owned(),
            Aid::Urge => "Дає своєму бійцю походити одразу".to_owned(),
            Aid::Protect(_) if english => format!("Wards one against: {against}"),
            Aid::Protect(_) => format!("Захищає одного від: {against}"),
        }
    }

    /// "3 turns", "3 ходи".
    fn turns(self, count: u32) -> String {
        match self {
            Self::English if count == 1 => "1 turn".to_owned(),
            Self::English => format!("{count} turns"),
            Self::Ukrainian => {
                let word = match (count % 10, count % 100) {
                    (1, tens) if tens != 11 => "хід",
                    (2..=4, tens) if !(12..=14).contains(&tens) => "ходи",
                    _ => "ходів",
                };
                format!("{count} {word}")
            }
        }
    }

    /// The building that has to stand first (its name already in this language).
    pub fn needs_building(self, building: &str) -> String {
        match self {
            Self::English => format!("Needs the {building} first"),
            Self::Ukrainian => format!("Спершу потрібна будівля «{building}»"),
        }
    }

    pub fn reached_level(self, name: &str, level: u32) -> String {
        match self {
            Self::English => format!("{name}: level {level}"),
            Self::Ukrainian => format!("{name}: рівень {level}"),
        }
    }

    /// A fighter's level and its experience bar: "Level 2 · 40 / 150".
    pub fn rank(self, level: u32, experience: u32, needed: u32) -> String {
        match self {
            Self::English => format!("Level {level} · {experience} / {needed}"),
            Self::Ukrainian => format!("Рівень {level} · {experience} / {needed}"),
        }
    }

    /// The player's gold on the map, with what comes in each turn: "Gold: 140 (+100)".
    pub fn gold(self, amount: u32, income: u32) -> String {
        self.resource(self.tr("Gold"), amount, income)
    }

    /// One of the player's resources on the map (`name` already in this language), with
    /// what comes in each turn if anything does: "Dawn mana: 20 (+10)".
    pub fn resource(self, name: &str, amount: u32, income: u32) -> String {
        if income > 0 {
            format!("{name}: {amount} (+{income})")
        } else {
            format!("{name}: {amount}")
        }
    }

    /// A battle's round counter (from 1): "Round 2".
    pub fn round(self, number: u32) -> String {
        match self {
            Self::English => format!("Round {number}"),
            Self::Ukrainian => format!("Раунд {number}"),
        }
    }

    /// A fighter's health on the battle's bar: "Health 115 / 140".
    pub fn hit_points(self, left: u32, whole: u32) -> String {
        format!("{} {left} / {whole}", self.tr("Health"))
    }

    /// Whom an attack may strike.
    pub fn reach_short(self, reach: Reach) -> &'static str {
        match (self, reach) {
            (Self::English, Reach::Melee) => "The nearest foes",
            (Self::English, Reach::Ranged) => "Any foe",
            (Self::English, Reach::Magic) => "All foes",
            (Self::Ukrainian, Reach::Melee) => "Найближчі вороги",
            (Self::Ukrainian, Reach::Ranged) => "Будь-який ворог",
            (Self::Ukrainian, Reach::Magic) => "Усі вороги",
        }
    }

    /// The display-change countdown: "Reverting in 12 s".
    pub fn reverting_in(self, seconds: u32) -> String {
        match self {
            Self::English => format!("Reverting in {seconds} s"),
            Self::Ukrainian => format!("Повернення через {seconds} с"),
        }
    }
}

/// Whether `english` has a Ukrainian translation (for coverage tests).
#[cfg(test)]
pub fn is_translated(english: &str) -> bool {
    ukrainian(english).is_some() || data::ukrainian(english).is_some()
}

fn ukrainian(english: &str) -> Option<&'static str> {
    Some(match english {
        // Main menu.
        "New game" => "Нова гра",
        "Against the computer" => "Проти комп'ютера",
        "Two players" => "Удвох",
        "Who plays the Ash Forge?" => "Хто грає за Кузню Попелу?",
        "Load game" => "Завантажити гру",
        "Settings" => "Налаштування",
        "Credits" => "Автори",
        "Exit" => "Вихід",
        // Credits.
        "CREDITS" => "АВТОРИ",
        "GAME DESIGN" => "ГЕЙМДИЗАЙН",
        "PROGRAMMING" => "ПРОГРАМУВАННЯ",
        "ART" => "ГРАФІКА",
        "SOUND DESIGN" => "ЗВУКОВИЙ ДИЗАЙН",
        "SPECIAL THANKS" => "ОСОБЛИВА ПОДЯКА",
        // Settings frame.
        "Audio" => "Звук",
        "Graphics" => "Графіка",
        "Display" => "Екран",
        "AUDIO OPTIONS" => "НАЛАШТУВАННЯ ЗВУКУ",
        "GRAPHICS OPTIONS" => "НАЛАШТУВАННЯ ГРАФІКИ",
        "DISPLAY OPTIONS" => "НАЛАШТУВАННЯ ЕКРАНА",
        "Basic" => "Основні",
        "Advanced" => "Розширені",
        "Back to Menu" => "Назад до меню",
        "Reset" => "Скинути",
        "Apply" => "Застосувати",
        "Default" => "Типові",
        "Apply changes?" => "Застосувати зміни?",
        "Some settings have not been applied." => "Деякі налаштування не застосовано.",
        "Discard" => "Відхилити",
        "Keep these display settings?" => "Залишити ці налаштування екрана?",
        "Keep" => "Залишити",
        "Revert" => "Повернути",
        "Cancel" => "Скасувати",
        "Reset changes?" => "Скинути зміни?",
        "Unapplied changes on all tabs will be discarded." => {
            "Незастосовані зміни на всіх вкладках буде скасовано."
        }
        "Apply settings?" => "Застосувати налаштування?",
        "The new settings will be saved." => "Нові налаштування буде збережено.",
        "Exit the game?" => "Вийти з гри?",
        // World map.
        "Return to the main menu?" => "Повернутися до головного меню?",
        "Main menu" => "Головне меню",
        "Unsaved progress will be lost." => "Незбережені зміни буде втрачено.",
        "Save game" => "Зберегти гру",
        // Squad screen.
        "Squad" => "Загін",
        "Back line" => "Задній ряд",
        "Front line" => "Передній ряд",
        "Close" => "Закрити",
        "Game saved" => "Гру збережено",
        "The game could not be saved" => "Не вдалося зберегти гру",
        // Load screen.
        "LOAD GAME" => "ЗАВАНТАЖИТИ ГРУ",
        "No saved games" => "Збережених ігор немає",
        "Loading…" => "Завантаження…",
        "A data file has a mistake, so the game plays with the numbers it was built with" => {
            "У файлі даних помилка, тож гра взяла числа, з якими її зібрано"
        }
        "Water" => "Вода",
        "Plains" => "Рівнина",
        "Forest" => "Ліс",
        "Hills" => "Пагорби",
        "Mountains" => "Гори",
        "Road" => "Дорога",
        "Bridge" => "Міст",
        "Fields" => "Поля",
        "Village" => "Село",
        "End turn" => "Кінець ходу",
        "View the map" => "Оглянути мапу",
        "Every rival on the map is defeated." => "Усіх суперників на мапі переможено.",
        "Your last figure has fallen." => "Ваш останній воїн загинув.",
        "Your capital has fallen." => "Вашу столицю захоплено.",
        // Two players at one computer.
        "The Order of Dawn" => "Орден Світанку",
        "The Ash Forge" => "Кузня Попелу",
        "The Order of Dawn's turn" => "Хід Ордену Світанку",
        "The Ash Forge's turn" => "Хід Кузні Попелу",
        "Pass the mouse to the player of the Order of Dawn." => {
            "Передайте мишу гравцеві Ордену Світанку."
        }
        "Pass the mouse to the player of the Ash Forge." => "Передайте мишу гравцеві Кузні Попелу.",
        "Diplomacy" => "Дипломатія",
        "Spy" => "Шпигун",
        "Scout" => "Розвідати",
        "Steal gold" => "Викрасти золото",
        "Poison them" => "Отруїти",
        "What your spy saw" => "Що побачив ваш шпигун",
        "The spy was caught and put to death." => "Шпигуна спіймали й стратили.",
        "Make peace" => "Укласти мир",
        "Make an alliance" => "Укласти союз",
        "Declare war" => "Оголосити війну",
        "Declare war?" => "Оголосити війну?",
        "An offer" => "Пропозиція",
        "Accept" => "Прийняти",
        "Refuse" => "Відмовитися",
        "War with the Order of Dawn" => "Війна з Орденом Світанку",
        "War with the Ash Forge" => "Війна з Кузнею Попелу",
        "Peace with the Order of Dawn" => "Мир з Орденом Світанку",
        "Peace with the Ash Forge" => "Мир із Кузнею Попелу",
        "Alliance with the Order of Dawn" => "Союз з Орденом Світанку",
        "Alliance with the Ash Forge" => "Союз із Кузнею Попелу",
        "The Order of Dawn refuses peace." => "Орден Світанку відмовляється від миру.",
        "The Order of Dawn accepts peace." => "Орден Світанку погоджується на мир.",
        "The Order of Dawn refuses the alliance." => "Орден Світанку відмовляється від союзу.",
        "The Order of Dawn accepts the alliance." => "Орден Світанку погоджується на союз.",
        "The Ash Forge refuses peace." => "Кузня Попелу відмовляється від миру.",
        "The Ash Forge accepts peace." => "Кузня Попелу погоджується на мир.",
        "The Ash Forge refuses the alliance." => "Кузня Попелу відмовляється від союзу.",
        "The Ash Forge accepts the alliance." => "Кузня Попелу погоджується на союз.",
        "The Order of Dawn offers peace." => "Орден Світанку пропонує мир.",
        "The Order of Dawn offers an alliance." => "Орден Світанку пропонує союз.",
        "The Ash Forge offers peace." => "Кузня Попелу пропонує мир.",
        "The Ash Forge offers an alliance." => "Кузня Попелу пропонує союз.",
        "Your offer goes to the Order of Dawn: it answers on its turn." => {
            "Пропозицію надіслано Ордену Світанку: відповідь — на його ходу."
        }
        "Your offer goes to the Ash Forge: it answers on its turn." => {
            "Пропозицію надіслано Кузні Попелу: відповідь — на її ходу."
        }
        "Your offer awaits the Order of Dawn's answer." => {
            "Ваша пропозиція чекає відповіді Ордену Світанку."
        }
        "Your offer awaits the Ash Forge's answer." => {
            "Ваша пропозиція чекає відповіді Кузні Попелу."
        }
        "War on the Order of Dawn begins with your next turn." => {
            "Війна з Орденом Світанку почнеться з вашого наступного ходу."
        }
        "War on the Ash Forge begins with your next turn." => {
            "Війна з Кузнею Попелу почнеться з вашого наступного ходу."
        }
        "The Order of Dawn declares war: it begins with its next turn." => {
            "Орден Світанку оголошує війну: вона почнеться з його наступного ходу."
        }
        "The Ash Forge declares war: it begins with its next turn." => {
            "Кузня Попелу оголошує війну: вона почнеться з її наступного ходу."
        }
        "Begin turn" => "Почати хід",
        "The Order of Dawn wins!" => "Орден Світанку перемагає!",
        "The Ash Forge wins!" => "Кузня Попелу перемагає!",
        "Every warrior of the Ash Forge is defeated." => "Усіх воїнів Кузні Попелу переможено.",
        "The capital of the Order of Dawn has fallen." => "Столицю Ордену Світанку захоплено.",
        "The last warrior of the Order of Dawn has fallen." => {
            "Останній воїн Ордену Світанку загинув."
        }
        // Battle.
        "Defend" => "Захищатися",
        "Retreat" => "Відступити",
        "To the map" => "На мапу",
        "Your turn" => "Ваш хід",
        "Enemy's turn" => "Хід ворога",
        "Victory!" => "Перемога!",
        "Defeat" => "Поразка",
        "Defending" => "Захист",
        "Wait" => "Чекати",
        "Waiting" => "Чекає",
        "Auto-battle" => "Автобій",
        "Manual" => "Вручну",
        "Auto-battle is on" => "Іде автобій",
        "Click an enemy to attack · right-click anyone to learn of them" => {
            "Клацніть ворога, щоб атакувати · права кнопка розкаже про будь-кого"
        }
        "Click an enemy: the spell falls on the whole squad" => {
            "Клацніть ворога: чари впадуть на весь загін"
        }
        "No enemy in reach: defend or wait" => "Ніхто не в досяжності: захищайтеся або чекайте",
        "Click an enemy to attack, or a wounded fighter of yours to heal" => {
            "Клацніть ворога, щоб атакувати, або свого пораненого, щоб зцілити"
        }
        "Click an enemy to attack, or one of yours to raise a war cry" => {
            "Клацніть ворога, щоб атакувати, або свого бійця, щоб кинути бойовий клич"
        }
        "War cry!" => "Бойовий клич!",
        "Click an enemy to attack, or a fighter of yours to help" => {
            "Клацніть ворога, щоб атакувати, або свого бійця, щоб допомогти"
        }
        "The battle is won: heal your own, or defend to leave it" => {
            "Бій виграно: зціліть своїх або натисніть «Захищатися», щоб завершити"
        }
        "Acts at once" => "Ходить одразу",
        "The squad retreated" => "Загін відступив",
        "Retreats" => "Відступає",
        "Miss" => "Промах",
        "No effect" => "Не діє",
        "Loses the turn" => "Пропускає хід",
        "Poisoned" => "Отруєно",
        "Poison" => "Отрута",
        "Frostbitten" => "Обморожено",
        "Frostbite" => "Мороз",
        "Scalded" => "Обпечено",
        "Burns" => "Опіки",
        "Paralyzed" => "Паралізовано",
        "Paralysis" => "Параліч",
        "Petrified" => "Скам'яніння",
        "Stone" => "Камінь",
        "Flees" => "Тікає",
        "Weakened" => "Ослаблено",
        "Blows" => "Удари",
        "Slowed" => "Сповільнено",
        "Slow" => "Повільний",
        "Armor broken" => "Броню розбито",
        "Drag it onto a wounded fighter of yours" => "Перетягніть на свого пораненого бійця",
        "Drag it onto a poisoned or paralyzed fighter of yours" => {
            "Перетягніть на свого отруєного чи паралізованого бійця"
        }
        "Drag it onto a fighter of yours" => "Перетягніть на свого бійця",
        "Drag it onto an enemy" => "Перетягніть на ворога",
        "Drag it onto an enemy: the storm strikes the whole squad" => {
            "Перетягніть на ворога: буря вдарить по всьому загону"
        }
        "No one needs it now" => "Зараз це нікому не потрібне",
        "The hero uses it on its own turn" => "Герой використає це у свій хід",
        "Cured" => "Зцілено",
        "Ward" => "Захист",
        // The window that tells of a fighter.
        "Hero" => "Герой",
        "Large creature" => "Велика істота",
        "Fallen" => "Загинув",
        "Left the battle" => "Покинув бій",
        "Source" => "Джерело",
        "Reach" => "Дальність",
        "Targets" => "Цілей",
        "Immunities" => "Імунітет",
        "Wards" => "Захист",
        "None" => "Немає",
        "Mind" => "Розум",
        "Life" => "Життя",
        "Death" => "Смерть",
        "Fire" => "Вогонь",
        "Earth" => "Земля",
        "Air" => "Повітря",
        "Turning to stone" => "Скам'яніння",
        "Fear" => "Страх",
        "Weakness" => "Слабкість",
        "Slowness" => "Повільність",
        "Broken armor" => "Розбита броня",
        "Afflicts" => "Насилає",
        "Drains" => "Висмоктує",
        "Helps" => "Допомагає",
        "Now" => "Зараз",
        // The capital and its garrison.
        "CAPITAL" => "СТОЛИЦЯ",
        "Capital" => "Столиця",
        // Resources.
        "Gold" => "Золото",
        "Dawn mana" => "Мана Світанку",
        "Ash mana" => "Мана Попелу",
        "Gold mine" => "Золота копальня",
        "Dawn mana source" => "Джерело Мани Світанку",
        "Ash mana source" => "Джерело Мани Попелу",
        "Treasure" => "Скарб",
        "Bag of goods" => "Мішок з добром",
        "Ruins" => "Руїни",
        "Looted ruins" => "Пограбовані руїни",
        "Guard" => "Варта",
        "Rival's turn" => "Хід суперника",
        "Merchant" => "Торговець",
        "Wizard's Tower" => "Вежа мага",
        "Mercenary Camp" => "Табір найманців",
        "Training Camp" => "Тренувальний табір",
        "Market" => "Ринок",
        // A resource market.
        "MARKET" => "РИНОК",
        "Click a row to buy or sell mana, up to 10 a click" => {
            "Клацніть рядок, щоб купити чи продати ману, до 10 за раз"
        }
        "Sold out this week" => "Цього тижня розпродано",
        "No mana to sell" => "Немає мани на продаж",
        // A training camp.
        "TRAINING CAMP" => "ТРЕНУВАЛЬНИЙ ТАБІР",
        "Click a fighter to fill its experience bar for gold: it grows as after a battle" => {
            "Клацніть бійця, щоб заповнити його шкалу досвіду за золото: він виросте, як після бою"
        }
        // A mercenary camp.
        "MERCENARY CAMP" => "ТАБІР НАЙМАНЦІВ",
        "Click a mercenary to hire it into the hero's squad" => {
            "Клацніть найманця, щоб найняти його в загін героя"
        }
        "Every mercenary is hired this week" => "Цього тижня всіх найманців уже найнято",
        "The squad has no free place" => "У загоні немає вільного місця",
        // A wizard's tower.
        "WIZARD'S TOWER" => "ВЕЖА МАГА",
        "Click a spell to learn it for gold: any level, as many a turn as the gold pays for" => {
            "Клацніть заклинання, щоб вивчити його за золото: будь-якого рівня, скільки завгодно за хід"
        }
        "Sold at wizard's towers" => "Продається у вежах мага",
        // The merchant's stall.
        "MERCHANT" => "ТОРГОВЕЦЬ",
        "Wares" => "Товари",
        "Nothing is left for sale" => "Більше нічого не продається",
        "Click a ware to buy it, or an item of the bag to sell it; worn items come off in the hero's window" => {
            "Клацніть товар, щоб купити, або річ у сумці, щоб продати; вдягнене знімають у вікні героя"
        }
        "Garrison" => "Гарнізон",
        "The hero stays with the squad" => "Герой лишається із загоном",
        "The squad has no leadership left for it" => "Загону бракує лідерства для нього",
        "The garrison has no place left for it" => "У гарнізоні немає місця для нього",
        "CITY" => "МІСТО",
        "Upgrade" => "Розбудувати",
        "The city is at its highest level" => "Місто вже найвищого рівня",
        // The capital's buildings.
        "BUILDINGS" => "БУДІВЛІ",
        "Buildings" => "Будівлі",
        "Build" => "Звести",
        "Back" => "Назад",
        "Built" => "Зведено",
        "One building a turn" => "Одна будівля за хід",
        "Not enough gold" => "Бракує золота",
        "A building opens a branch of fighters or a level of spells" => {
            "Будівля відкриває гілку бійців або рівень заклинань"
        }
        // The spell book.
        "Spells" => "Заклинання",
        "SPELLS" => "ЗАКЛИНАННЯ",
        "Learn one spell a turn; cast each learned spell once a turn" => {
            "Вивчайте одне заклинання за хід; кожне вивчене чаруйте раз на хід"
        }
        "Learn" => "Вивчити",
        "Cast" => "Чарувати",
        "Learned" => "Вивчено",
        "Learned · cast this turn" => "Вивчено · уже чаровано цього ходу",
        "Learned · not enough mana" => "Вивчено · бракує мани",
        // Casting on the map.
        "Choose an enemy squad" => "Оберіть ворожий загін",
        "Choose a squad of yours" => "Оберіть свій загін",
        "Choose a tile" => "Оберіть клітинку",
        "That tile lies under the fog of war" => "Ця клітинка під туманом війни",
        "No enemy squad stands there" => "Тут немає ворожого загону",
        "No squad of yours stands there" => "Тут немає вашого загону",
        "Nobody there can lose more health" => "Тут ніхто вже не втратить здоров'я",
        "Everyone in that squad is whole" => "У цьому загоні всі цілі",
        "That squad is warded already" => "Цей загін уже під захистом",
        "The fog has lifted there already" => "Туман тут уже розвіявся",
        "One spell a turn" => "Одне заклинання за хід",
        "Not enough mana" => "Бракує мани",
        // Hiring in the capital.
        "HIRE" => "НАЙМ",
        "Hire" => "Найняти",
        "Hire a hero" => "Найняти героя",
        "No hero in the capital" => "У столиці немає героя",
        "The place is taken" => "Місце зайняте",
        "Someone stands in the capital" => "У столиці вже хтось стоїть",
        "A fighter for the capital's garrison" => "Боєць до гарнізону столиці",
        "A fighter for the hero's squad" => "Боєць до загону героя",
        "A hero comes out onto the capital's tile" => "Герой вийде на клітинку столиці",
        "Drag fighters · double-click the hero to see its items · right-click anyone to learn of them" => {
            "Перетягуйте бійців · подвійний клік на герої — його речі · права кнопка — про бійця"
        }
        "Drag fighters · click an empty place to hire one · double-click the hero to see its items · right-click anyone to learn of them" => {
            "Перетягуйте бійців · клік на порожньому місці — найняти · подвійний на герої — його речі · права кнопка — про бійця"
        }
        "Drag fighters · click an empty place to hire one · right-click anyone to learn of them" => {
            "Перетягуйте бійців · клік на порожньому місці — найняти · права кнопка — про бійця"
        }
        "Drag fighters and items" => "Перетягуйте бійців і речі",
        "Click to give the hero a name" => "Клік — змінити ім'я героя",
        "Enter: keep it · Esc: leave it" => "Enter — зберегти · Esc — лишити як було",
        // Items, those a hero wears and those in its bag.
        "Bag" => "Сумка",
        "The bag is empty" => "Сумка порожня",
        "Previous" => "Попередні",
        "Next" => "Наступні",
        "Double-click it or drag it onto the hero to put it on" => {
            "Клацніть двічі або перетягніть на героя, щоб вдягнути"
        }
        "Double-click it or drag it into the bag to take it off" => {
            "Клацніть двічі або перетягніть у сумку, щоб зняти"
        }
        "Drag it onto a wounded fighter" => "Перетягніть на пораненого бійця",
        "It goes into battle with the hero" => "Герой візьме його в бій",
        "Two kinds go into battle: drag it before them" => {
            "У бій беруть два види: поставте його перед ними"
        }
        "The squad needs the leadership it gives" => "Загону потрібне лідерство, яке він дає",
        "It is used in battle only" => "Його використовують лише в бою",
        "Already at full health" => "Здоров'я вже повне",
        "Potion" => "Зілля",
        "Scroll" => "Сувій",
        "Weapon" => "Зброя",
        "Armor" => "Обладунок",
        "Amulet" => "Амулет",
        // The hero's window.
        "Leadership" => "Лідерство",
        "Level" => "Рівень",
        "Moves" => "Ходи",
        "Sight" => "Огляд",
        "Experience" => "Досвід",
        "LEADER ABILITIES" => "ЗДІБНОСТІ ЛІДЕРА",
        "None yet" => "Ще жодного",
        "Damage" => "Шкода",
        "Health" => "Здоров'я",
        "Initiative" => "Ініціатива",
        "Protection" => "Броня",
        "Accuracy" => "Влучність",
        "Blow" => "Удар",
        // Hero skills.
        "NEW SKILL" => "НОВЕ ВМІННЯ",
        "Choose a skill to learn" => "Оберіть уміння, яке герой опанує",
        "Skills" => "Уміння",
        // Updates.
        "Update available" => "Доступне оновлення",
        "Changelog" => "Що нового",
        "Later" => "Пізніше",
        "Download" => "Завантажити",
        "Download it from the game's page." => "Завантажте її зі сторінки гри.",
        "Update" => "Оновити",
        "Restore defaults?" => "Відновити типові налаштування?",
        "Restore" => "Відновити",
        "Settings on this tab will return to their default values." => {
            "Налаштування цієї вкладки повернуться до типових значень."
        }
        // Section headings.
        "General" => "Загальні",
        "Rendering & Upscaling" => "Рендеринг і масштабування",
        "Textures & Materials" => "Текстури та матеріали",
        "Lighting & Shadows" => "Освітлення та тіні",
        "Effects & Particles" => "Ефекти та частинки",
        "Geometry & Environment" => "Геометрія та оточення",
        "Reflections & Water" => "Відображення та вода",
        "Atmosphere" => "Атмосфера",
        "Post Processing" => "Постобробка",
        "Frame Rate & Synchronization" => "Частота кадрів",
        "Display Calibration" => "Калібрування",
        // Values. (Setting names themselves stay in English.)
        "Monitor" => "Монітор",
        "Not Supported" => "Не підтримується",
        "Low" => "Низька",
        "Medium" => "Середня",
        "High" => "Висока",
        "Ultra" => "Ультра",
        "Custom" => "Власна",
        "Off" => "Вимк.",
        "On" => "Увімк.",
        "Native AA" => "Нативне AA",
        "Quality" => "Якість",
        "Balanced" => "Баланс",
        "Performance" => "Продуктивність",
        "Bilinear" => "Білінійна",
        "Trilinear" => "Трилінійна",
        "Anisotropic 2×" => "Анізотропна 2×",
        "Anisotropic 4×" => "Анізотропна 4×",
        "Anisotropic 8×" => "Анізотропна 8×",
        "Anisotropic 16×" => "Анізотропна 16×",
        "Near" => "Близька",
        "Far" => "Далека",
        "Windowed" => "Віконний",
        "Borderless" => "Без рамки",
        "Fullscreen" => "Повноекранний",
        "Auto" => "Авто",
        "Unlimited" => "Без обмежень",
        "Primary" => "Основний",
        "Secondary" => "Другий",
        "Hz" => "Гц",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::settings::graphics::{
        EffectLevel, OptionalQuality, ShadowDistance, TextureFiltering, UpscalingQuality,
    };
    use crate::game::settings::{BackgroundFrameRateLimit, DisplayMode, Quality};

    fn labels<T: OptionValue>() -> impl Iterator<Item = &'static str> {
        T::ALL.iter().map(|value| value.label())
    }

    #[test]
    fn english_is_the_key_and_the_fallback() {
        assert_eq!(Language::English.tr("Apply"), "Apply");
        assert_eq!(Language::Ukrainian.tr("Apply"), "Застосувати");
        assert_eq!(
            Language::Ukrainian.tr("FXAA"),
            "FXAA",
            "untranslated stays English"
        );
        assert_eq!(Language::Ukrainian.reverting_in(7), "Повернення через 7 с");
        assert_eq!(Language::English.reverting_in(7), "Reverting in 7 s");
    }

    #[test]
    fn every_text_the_code_asks_for_is_translated() {
        // Written the same in both languages.
        const SAME: [&str; 1] = ["FXAA"];
        fn look(dir: &std::path::Path, missing: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    look(&path, missing);
                    continue;
                }
                let code = std::fs::read_to_string(&path).unwrap();
                // (Put together here, so that it does not find itself.)
                for asked in code.split(concat!(".tr", "(")).skip(1) {
                    let Some(text) = asked.trim_start().strip_prefix('"') else {
                        continue;
                    };
                    let text = text.split('"').next().unwrap();
                    let known = ukrainian(text).or_else(|| data::ukrainian(text));
                    if known.is_none() && !SAME.contains(&text) {
                        missing.push(format!("{}: {text}", path.display()));
                    }
                }
            }
        }
        let game = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/game");
        let mut missing = Vec::new();
        look(&game, &mut missing);
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn saves_are_named_and_dated_in_both_languages() {
        assert_eq!(Language::English.save_name(None), "Autosave");
        assert_eq!(Language::Ukrainian.save_name(Some(3)), "Збереження 3");
        let ago = |language: Language, seconds| language.ago(seconds);
        assert_eq!(ago(Language::English, 59), "just now");
        assert_eq!(ago(Language::English, 5 * 60 + 30), "5 min ago");
        assert_eq!(ago(Language::English, 2 * 3600), "2 h ago");
        assert_eq!(ago(Language::English, 86_400 + 5), "1 day ago");
        assert_eq!(ago(Language::English, 3 * 86_400), "3 days ago");
        assert_eq!(ago(Language::Ukrainian, 10), "щойно");
        assert_eq!(ago(Language::Ukrainian, 7 * 60), "7 хв тому");
        assert_eq!(ago(Language::Ukrainian, 5 * 3600), "5 год тому");
        assert_eq!(ago(Language::Ukrainian, 4 * 86_400), "4 дн. тому");
    }

    #[test]
    fn turns_are_counted_in_both_languages() {
        let ukrainian = [1, 2, 4, 5, 11, 12, 21, 22, 25].map(|n| Language::Ukrainian.turns(n));
        assert_eq!(
            ukrainian,
            [
                "1 хід",
                "2 ходи",
                "4 ходи",
                "5 ходів",
                "11 ходів",
                "12 ходів",
                "21 хід",
                "22 ходи",
                "25 ходів"
            ]
        );
        assert_eq!(Language::English.turns(1), "1 turn");
        assert_eq!(Language::English.turns(3), "3 turns");
    }

    #[test]
    fn finds_are_told_in_both_languages() {
        let mut riches = Treasury::of_gold(150);
        riches.add(Treasury::of_mana(Mana::Dawn, 15));
        assert_eq!(
            Language::English.riches_found(riches),
            "Treasure: +150 gold · Dawn mana +15"
        );
        assert_eq!(
            Language::Ukrainian.riches_found(riches),
            "Скарб: +150 золота · Мана Світанку +15"
        );
        assert_eq!(
            Language::Ukrainian.riches_found(Treasury::of_mana(Mana::Ash, 5)),
            "Скарб: Мана Попелу +5"
        );
        assert_eq!(
            Language::Ukrainian.goods_found(&["Камінь-оберіг", "Цілюще зілля"]),
            "Мішок з добром: Камінь-оберіг, Цілюще зілля"
        );
        assert_eq!(
            Language::English.goods_found(&["A", "B", "C", "D", "E", "F"]),
            "Bag of goods: A, B, C, D and 2 more"
        );
        assert_eq!(
            Language::English.ruins_looted(250, &["Seal of Command", "Scroll of Storm"]),
            "Ruins: +250 gold · Seal of Command, Scroll of Storm"
        );
        assert_eq!(
            Language::Ukrainian.ruins_looted(250, &["Печатка", "Сувій бурі"]),
            "Руїни: +250 золота · Печатка, Сувій бурі"
        );
        assert_eq!(
            Language::English.battle_told("Warlord", "Garrison", Some("Warlord")),
            "Warlord — Garrison: Warlord wins"
        );
        assert_eq!(
            Language::Ukrainian.battle_told("Воєвода", "Варта", Some("Варта")),
            "Воєвода — Варта: перемагає Варта"
        );
        assert_eq!(
            Language::Ukrainian.battle_told("Воєвода", "Гарнізон", None),
            "Воєвода — Гарнізон: нічия"
        );
        assert_eq!(
            Language::Ukrainian.ruins_looted(80, &[]),
            "Руїни: +80 золота"
        );
        assert_eq!(
            Language::Ukrainian.ruins_looted(0, &["Камінь-оберіг"]),
            "Руїни: Камінь-оберіг"
        );
        assert_eq!(Language::Ukrainian.tr("Looted ruins"), "Пограбовані руїни");
        assert_eq!(Language::Ukrainian.tr("Guard"), "Варта");
    }

    #[test]
    fn deals_are_told_in_both_languages() {
        let (english, ukrainian) = (Language::English, Language::Ukrainian);
        assert_eq!(
            english.deal(true, "Tempered Sword", &english.gold_amount(150)),
            "Bought: Tempered Sword for 150 gold"
        );
        assert_eq!(
            ukrainian.deal(false, "Камінь-оберіг", &ukrainian.gold_amount(50)),
            "Продано: Камінь-оберіг за 50 золота"
        );
        assert_eq!(
            ukrainian.sale(&ukrainian.gold_amount(12)),
            "продати за 12 золота"
        );
        assert_eq!(
            ukrainian.bought_spell("Градова буря", &ukrainian.gold_amount(350)),
            "Вивчено: Градова буря за 350 золота"
        );
        assert_eq!(
            ukrainian.hired_mercenary("Танцюрист клинків", &ukrainian.gold_amount(185)),
            "Найнято: Танцюрист клинків за 185 золота"
        );
        assert_eq!(
            ukrainian.trained(
                "Лицар Егіди",
                &ukrainian.level(3),
                &ukrainian.gold_amount(70)
            ),
            "Навчено: Лицар Егіди → рівень 3 за 70 золота"
        );
        assert_eq!(
            english.lesson(110, &english.level(2)),
            "+110 experience → level 2"
        );
        assert_eq!(
            ukrainian.camp_squad(2, 3, 8),
            "Лідерство 2 / 3 · Нові найманці на 8-й день"
        );
        assert_eq!(
            english.market_deal(false, &english.mana_amount(Mana::Ash, 4)),
            "Sell 4 Ash mana"
        );
        assert_eq!(
            ukrainian.market_rate(5, false, 25),
            "5 золота за одиницю · у вас 25"
        );
        assert_eq!(english.new_stock(15), "New stock on day 15");
        assert_eq!(ukrainian.new_stock(8), "Новий запас на 8-й день");
        assert_eq!(
            ukrainian.deal(
                true,
                &ukrainian.mana_amount(Mana::Dawn, 10),
                &ukrainian.gold_amount(100)
            ),
            "Куплено: 10 мани Світанку за 100 золота"
        );
        assert_eq!(
            Language::English.mercenary("Blade Dancer", 2),
            "Blade Dancer · level 2"
        );
    }

    #[test]
    fn casts_are_told_in_both_languages() {
        let (english, ukrainian) = (Language::English, Language::Ukrainian);
        assert_eq!(
            english.cast_hint("Sunlance", "Choose an enemy squad"),
            "Sunlance: Choose an enemy squad · Esc to cancel"
        );
        assert_eq!(
            ukrainian.cast_result("Сонячний спис", Cast::Struck(75)),
            "Сонячний спис: ворожий загін втратив 75 здоров'я"
        );
        assert_eq!(
            ukrainian.cast_result("Цілюще світло", Cast::Mended(40)),
            "Цілюще світло: ваш загін відновив 40 здоров'я"
        );
        assert_eq!(
            english.cast_result("Shield of First Light", Cast::Warded(25)),
            "Shield of First Light: your squad takes 25% less damage until your next turn"
        );
        assert_eq!(
            ukrainian.cast_result("Ранкова ясність", Cast::Revealed),
            "Ранкова ясність: туман розвіявся"
        );
    }

    #[test]
    fn spells_are_told_in_both_languages() {
        let (english, ukrainian) = (Language::English, Language::Ukrainian);
        assert_eq!(english.mana_amount(Mana::Dawn, 20), "20 Dawn mana");
        assert_eq!(ukrainian.mana_amount(Mana::Ash, 5), "5 мани Попелу");
        assert_eq!(
            english.spell_info(2, Mana::Dawn, 25),
            "Level 2 · A cast: 25 Dawn mana"
        );
        assert_eq!(
            ukrainian.spell_info(1, Mana::Dawn, 10),
            "Рівень 1 · Чари: 10 мани Світанку"
        );
        assert_eq!(ukrainian.spells_of_level(2), "Заклинання 2-го рівня");
        assert_eq!(
            english.spell_effect(SpellEffect::Strike(25)),
            "25 damage to each fighter of an enemy squad"
        );
        assert_eq!(
            ukrainian.spell_effect(SpellEffect::Mend(40)),
            "Кожному бійцю вашого загону +40 здоров'я"
        );
        assert_eq!(
            ukrainian.spell_effect(SpellEffect::Ward(25)),
            "Ваш загін: −25% шкоди до наступного ходу"
        );
        for (radius, text) in [
            (1, "Розсіює туман війни на 1 клітинку довкола"),
            (3, "Розсіює туман війни на 3 клітинки довкола"),
            (5, "Розсіює туман війни на 5 клітинок довкола"),
            (12, "Розсіює туман війни на 12 клітинок довкола"),
        ] {
            assert_eq!(ukrainian.spell_effect(SpellEffect::Reveal(radius)), text);
        }
    }

    #[test]
    fn language_names_are_in_their_own_language() {
        assert_eq!(Language::English.label(), "English");
        assert_eq!(Language::Ukrainian.label(), "Українська");
        assert_eq!(Language::default(), Language::English);
    }

    #[test]
    fn every_named_option_value_is_translated() {
        let values = labels::<Quality>()
            .chain(labels::<OptionalQuality>())
            .chain(labels::<EffectLevel>())
            .chain(labels::<ShadowDistance>())
            .chain(labels::<TextureFiltering>())
            .chain(labels::<UpscalingQuality>())
            .chain(labels::<DisplayMode>())
            .chain(labels::<bool>())
            .chain(["Custom", "Auto", "Primary", "Secondary", "Hz"])
            .chain([BackgroundFrameRateLimit::Unlimited.label()]);
        for value in values {
            assert!(is_translated(value), "{value}");
        }
    }

    /// Every character the interface can show (all menu texts, translations and the
    /// Ukrainian alphabet) has a glyph in both bundled font files.
    #[test]
    fn the_interface_font_covers_every_text() {
        use glyphon::{FontSystem, fontdb};
        use std::path::PathBuf;

        let assets = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"));
        let paths: Vec<PathBuf> = UI_FONTS.iter().map(|font| assets.join(font)).collect();
        let mut db = fontdb::Database::new();
        let families = crate::engine::render::ui_renderer::load_bundled_fonts(&mut db, &paths);
        assert_eq!(families, ["Inter", "Alegreya"]);
        let faces: Vec<(fontdb::ID, fontdb::Weight)> =
            db.faces().map(|face| (face.id, face.weight)).collect();
        assert_eq!(faces.len(), UI_FONTS.len(), "one face per file");

        let sources = [
            include_str!("locale.rs"),
            include_str!("menus/main_menu.rs"),
            include_str!("menus/settings_screen.rs"),
            include_str!("menus/credits_screen.rs"),
            include_str!("settings/mod.rs"),
            include_str!("settings/graphics.rs"),
            include_str!("settings/display.rs"),
            include_str!("../../assets/data/items.toml"),
            include_str!("../../assets/data/spells.toml"),
            include_str!("../../assets/data/skills.toml"),
            include_str!("../../assets/data/units.toml"),
            include_str!("../../assets/data/buildings.toml"),
            "АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯабвгґдеєжзиіїйклмнопрстуфхцчшщьюяʼ’«»№",
        ];
        let mut needed: Vec<char> = sources
            .iter()
            .flat_map(|text| text.chars())
            .filter(|c| !c.is_control() && !c.is_whitespace())
            .collect();
        needed.sort_unstable();
        needed.dedup();

        let mut fonts = FontSystem::new_with_locale_and_db("en-US".into(), db);
        for (id, weight) in faces {
            let font = fonts.get_font(id, weight).expect("bundled face loads");
            let charmap = font.as_swash().charmap();
            assert_eq!(
                charmap.map('\u{4E2D}'),
                0,
                "the check can tell a missing glyph"
            );
            let missing: String = needed.iter().filter(|&&c| charmap.map(c) == 0).collect();
            assert!(
                missing.is_empty(),
                "{weight:?} lacks glyphs for {missing:?}"
            );
        }
    }
}
