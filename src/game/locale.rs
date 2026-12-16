//! Interface languages and the menu translations.
//!
//! The English text doubles as the translation key: `language.tr("Apply")`. A missing
//! translation falls back to English; tests list the texts that must have one. Language
//! names are always shown in their own language; setting names ("Anti-Aliasing",
//! "V-Sync", ...) and proper names (credits) are never translated.

use serde::{Deserialize, Serialize};

use super::settings::OptionValue;
use super::world::battle::Effect;
use super::world::economy::{Mana, Treasury};
use super::world::items::Boost;
use super::world::spells::SpellEffect;

/// The interface font (Inter, SIL Open Font License, `assets/fonts/Inter-LICENSE.txt`),
/// relative to the assets directory: regular and bold. It must cover every language's
/// text (tested below).
pub const UI_FONTS: [&str; 2] = ["fonts/Inter-Regular.ttf", "fonts/Inter-Bold.ttf"];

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
            Self::Ukrainian => ukrainian(english).unwrap_or(english),
        }
    }

    /// Update button: an installable newer version.
    pub fn update_to(self, version: &str) -> String {
        match self {
            Self::English => format!("Update to {version}"),
            Self::Ukrainian => format!("Оновити до {version}"),
        }
    }

    /// Update button: a newer version this build cannot install (development run).
    pub fn update_available(self, version: &str) -> String {
        match self {
            Self::English => format!("{version} available"),
            Self::Ukrainian => format!("Доступна {version}"),
        }
    }

    /// Update button while downloading.
    pub fn downloading(self, percent: u32) -> String {
        match self {
            Self::English => format!("Downloading {percent}%"),
            Self::Ukrainian => format!("Завантаження {percent}%"),
        }
    }

    /// The update confirmation's message.
    pub fn update_message(self, version: &str) -> String {
        match self {
            Self::English => format!("{version} will be downloaded and the game will restart."),
            Self::Ukrainian => format!("{version} буде завантажено, і гра перезапуститься."),
        }
    }

    /// A land of the world map by its number (1: the first): "Land 3".
    pub fn land(self, number: usize) -> String {
        match self {
            Self::English => format!("Land {number}"),
            Self::Ukrainian => format!("Земля {number}"),
        }
    }

    /// The world map's day counter (from 1): "Day 3".
    pub fn day(self, number: u32) -> String {
        match self {
            Self::English => format!("Day {number}"),
            Self::Ukrainian => format!("День {number}"),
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
            parts.push(match self {
                Self::English => format!("+{} gold", riches.gold),
                Self::Ukrainian => format!("+{} золота", riches.gold),
            });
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
        const NAMED: usize = 4;
        let listed = names[..names.len().min(NAMED)].join(", ");
        let more = names.len().saturating_sub(NAMED);
        let bag = self.tr("Bag of goods");
        match (self, more) {
            (_, 0) => format!("{bag}: {listed}"),
            (Self::English, _) => format!("{bag}: {listed} and {more} more"),
            (Self::Ukrainian, _) => format!("{bag}: {listed} і ще {more}"),
        }
    }

    /// The experience a battle gave: "Experience: +50 to each fighter left standing".
    pub fn experience_each(self, points: u32) -> String {
        match self {
            Self::English => format!("Experience: +{points} to each fighter left standing"),
            Self::Ukrainian => format!("Досвід: +{points} кожному, хто вистояв"),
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
            Boost::Moves(points) if english => format!("Movement points +{points}"),
            Boost::Moves(points) => format!("Очки руху +{points}"),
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

    /// A supply in battle: its name and how many the hero has ("Healing Draught ×2").
    pub fn supply_count(self, name: &'static str, count: usize) -> String {
        if count > 1 {
            format!("{} ×{count}", self.tr(name))
        } else {
            self.tr(name).to_owned()
        }
    }

    /// A hero as its items leave it: "Health 120 / 150 · Damage 30–45 · Initiative 50 ·
    /// Armor 10% · Movement points 80".
    pub fn hero_stats(
        self,
        [health, whole]: [u32; 2],
        [low, high]: [u32; 2],
        initiative: u32,
        armor: u32,
        moves: u32,
    ) -> String {
        match self {
            Self::English => format!(
                "Health {health} / {whole} · Damage {low}–{high} · Initiative {initiative} · \
                 Armor {armor}% · Movement points {moves}"
            ),
            Self::Ukrainian => format!(
                "Здоров'я {health} / {whole} · Шкода {low}–{high} · Ініціатива {initiative} · \
                 Броня {armor}% · Очки руху {moves}"
            ),
        }
    }

    /// A fighter's health: "Health 45 / 100".
    pub fn health(self, health: u32, whole: u32) -> String {
        match self {
            Self::English => format!("Health {health} / {whole}"),
            Self::Ukrainian => format!("Здоров'я {health} / {whole}"),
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
    ukrainian(english).is_some()
}

fn ukrainian(english: &str) -> Option<&'static str> {
    Some(match english {
        // Main menu.
        "New game" => "Нова гра",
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
        "SQUAD" => "ЗАГІН",
        "Back line" => "Задній ряд",
        "Front line" => "Передній ряд",
        "Click a fighter, then the place to move it to" => {
            "Клацніть бійця, потім місце, куди його поставити"
        }
        "Click the place to move it to" => "Клацніть місце, куди його поставити",
        "Close" => "Закрити",
        // Figure kinds.
        "Paladin" => "Паладин",
        "Aegis Knight" => "Лицар Егіди",
        "Gilded Aegis" => "Позолочена Егіда",
        "Ironbound Warlord" => "Залізний воєвода",
        "Stonebound Sentinel" => "Камʼяний вартовий",
        "Crimson Harbinger" => "Багряний провісник",
        "Underdark Blade Dancer" => "Танцюрист клинків",
        "Knight" => "Лицар",
        "Dragon" => "Дракон",
        "Game saved" => "Гру збережено",
        "The game could not be saved" => "Не вдалося зберегти гру",
        // Load screen.
        "LOAD GAME" => "ЗАВАНТАЖИТИ ГРУ",
        "No saved games" => "Збережених ігор немає",
        "Loading…" => "Завантаження…",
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
        "Every enemy on the map is defeated." => "Усіх ворогів на мапі переможено.",
        "Your last figure has fallen." => "Ваш останній воїн загинув.",
        // Battle.
        "Attack" => "Атакувати",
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
        "Click an enemy to attack" => "Клацніть ворога, щоб атакувати",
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
        "Poisoned" => "Отруєно",
        "Paralyzed" => "Паралізовано",
        "Loses the turn" => "Пропускає хід",
        "Poison" => "Отрута",
        "Paralysis" => "Параліч",
        "Item" => "Предмет",
        "Choose an item to use" => "Виберіть предмет",
        "Click a wounded fighter of yours" => "Клацніть свого пораненого бійця",
        "Click a poisoned or paralyzed fighter of yours" => {
            "Клацніть свого отруєного чи паралізованого бійця"
        }
        "Click a fighter of yours" => "Клацніть свого бійця",
        "Click an enemy" => "Клацніть ворога",
        "Click an enemy: the storm strikes the whole squad" => {
            "Клацніть ворога: буря вдарить по всьому загону"
        }
        "Cured" => "Зцілено",
        "Ward" => "Захист",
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
        "Gilded Hall" => "Золочена зала",
        "Mage Tower" => "Вежа магії",
        "One building a turn" => "Одна будівля за хід",
        "Not enough gold" => "Бракує золота",
        "A building opens a branch of fighters or a level of spells" => {
            "Будівля відкриває гілку бійців або рівень заклинань"
        }
        // The spell book.
        "Spells" => "Заклинання",
        "SPELLS" => "ЗАКЛИНАННЯ",
        "One spell a turn, learned with mana; the Mage Tower opens level 2" => {
            "Одне заклинання за хід, за ману; 2-й рівень відкриває Вежа магії"
        }
        "Learn" => "Вивчити",
        "Learned" => "Вивчено",
        "One spell a turn" => "Одне заклинання за хід",
        "Not enough mana" => "Бракує мани",
        "Sunlance" => "Сонячний спис",
        "Healing Light" => "Цілюще світло",
        "Morning Clarity" => "Ранкова ясність",
        "Shield of First Light" => "Щит першого світла",
        "Radiant Judgement" => "Сяйний присуд",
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
        "Click a fighter to move it, or an empty place to hire one" => {
            "Клацніть бійця, щоб перемістити його, або порожнє місце, щоб найняти"
        }
        // Items and the hero's equipment.
        "EQUIPMENT" => "СПОРЯДЖЕННЯ",
        "Equipment" => "Спорядження",
        "Worn" => "Вдягнено",
        "Bag" => "Сумка",
        "Empty" => "Порожньо",
        "The bag is empty" => "Сумка порожня",
        "Previous" => "Попередні",
        "Next" => "Наступні",
        "Click an item in the bag to wear or drink it, or a worn one to take it off" => {
            "Клацніть предмет у сумці, щоб вдягнути чи випити його, або вдягнений, щоб зняти"
        }
        "Click a wounded fighter to heal, or the potion again to put it away" => {
            "Клацніть пораненого бійця, щоб вилікувати, або зілля ще раз, щоб відкласти"
        }
        "Heal whom?" => "Кого лікувати?",
        "The squad needs the leadership it gives" => "Загону потрібне лідерство, яке він дає",
        "It is used in battle only" => "Його використовують лише в бою",
        "Already at full health" => "Здоров'я вже повне",
        "Potion" => "Зілля",
        "Scroll" => "Сувій",
        "Healing Draught" => "Цілюще зілля",
        "Purifying Draught" => "Очисне зілля",
        "Draught of Might" => "Зілля сили",
        "Stoneskin Draught" => "Зілля кам'яної шкіри",
        "Scroll of Fire" => "Сувій вогню",
        "Scroll of Storm" => "Сувій бурі",
        "Scroll of Binding" => "Сувій скування",
        "Weapon" => "Зброя",
        "Armor" => "Обладунок",
        "Amulet" => "Амулет",
        "Tempered Sword" => "Загартований меч",
        "Dawnsteel Blade" => "Клинок світанкової сталі",
        "Riveted Hauberk" => "Клепана кольчуга",
        "Bastion Plate" => "Обладунок-бастіон",
        "Wayfarer's Charm" => "Оберіг мандрівника",
        "Quickening Locket" => "Медальйон прудкості",
        "Seal of Command" => "Печатка проводиря",
        "Warding Stone" => "Камінь-оберіг",
        // Hero skills.
        "NEW SKILL" => "НОВЕ ВМІННЯ",
        "Choose a skill to learn" => "Оберіть уміння, яке герой опанує",
        "Skills" => "Уміння",
        "Toughness" => "Витривалість",
        "Might" => "Міць",
        "Swiftness" => "Стрімкість",
        "Shield Wall" => "Стіна щитів",
        "Pathfinder" => "Слідопит",
        "Respite" => "Перепочинок",
        "Mentor" => "Наставник",
        "Plunder" => "Здобич",
        "The hero's health +15%" => "Здоров'я героя +15%",
        "The hero's blows and healing +15%" => "Удари й зцілення героя +15%",
        "The whole squad's initiative +10%" => "Ініціатива всього загону +10%",
        "The squad takes 10% less damage" => "Загін отримує на 10% менше шкоди",
        "+2 steps of movement each day" => "+2 кроки руху щодня",
        "The squad heals 10% each day" => "Загін щодня відновлює 10% здоров'я",
        "The squad gains 20% more experience" => "Загін здобуває на 20% більше досвіду",
        "Victories bring 25% more gold" => "Перемоги приносять на 25% більше золота",
        // Updates.
        "Checking…" => "Перевірка…",
        "Up to date" => "Актуальна версія",
        "Updates" => "Оновлення",
        "Restarting…" => "Перезапуск…",
        "Retry update" => "Повторити",
        "Install the update?" => "Встановити оновлення?",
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
        assert_eq!(
            Language::Ukrainian.supply_count("Scroll of Fire", 2),
            "Сувій вогню ×2"
        );
        assert_eq!(
            Language::English.supply_count("Scroll of Fire", 1),
            "Scroll of Fire"
        );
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
        assert_eq!(families, ["Inter"]);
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
