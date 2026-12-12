//! Skills SWARFARM mis en cache dans `data/skills.json` : formule de dégâts et montées par skill.

use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::bestiary::{fetch_all, load_json, save_json};

pub const URL: &str = "https://swarfarm.com/api/v2/skills/";

/// Une montée de skill, par exemple `{"effect": "Damage +{0}%", "amount": 5}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Upgrade {
    pub effect: String,
    pub amount: f64,
}

/// Un skill tel que donné par SWARFARM. Se lit aussi bien depuis l'API (où
/// `multiplier_formula_raw` est un texte JSON) que depuis le cache (où il est déjà décodé).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    pub com2us_id: u32,
    pub name: String,
    /// 1 à 4 ; SWARFARM donne -1 à quelques skills spéciaux.
    pub slot: i8,
    pub passive: bool,
    /// Nombre de coups ; SWARFARM donne 0 quand il manque : voir [`Skill::hits`].
    pub hits: u32,
    /// La formule en texte, pour l'affichage.
    pub multiplier_formula: String,
    #[serde(deserialize_with = "decoded_terms")]
    pub multiplier_formula_raw: Vec<Vec<Value>>,
    /// Une montée par niveau à partir du niveau 2.
    pub upgrades: Vec<Upgrade>,
    /// La clé SWARFARM du skill (celle que listent les monstres de l'API) ; 0 dans un vieux cache.
    #[serde(default, deserialize_with = "null_default")]
    pub id: u32,
    /// Cooldown de base en tours ; `None` sans cooldown (ou vieux cache).
    #[serde(default, deserialize_with = "null_default")]
    pub cooltime: Option<u8>,
    /// Le skill touche tous les ennemis.
    #[serde(default, deserialize_with = "null_default")]
    pub aoe: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub effects: Vec<SkillEffect>,
}

/// Un effet d'un skill (buff, debuff, barre d'attaque...), tel que donné par SWARFARM.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "RawEffect")]
pub struct SkillEffect {
    /// Par exemple `Decrease DEF`, `Increase ATK`, `Increase ATB`, `Decrease ATB`.
    pub name: String,
    pub chance: Option<f64>,
    pub quantity: Option<f64>,
    pub single_target: bool,
    pub aoe: bool,
    pub self_effect: bool,
    pub all: bool,
    pub on_death: bool,
    pub note: Option<String>,
}

/// Les deux formes d'un effet : celle de l'API (`effect: {name}`) et celle du cache (`name`).
#[derive(Deserialize)]
struct RawEffect {
    #[serde(default, deserialize_with = "null_default")]
    name: String,
    #[serde(default)]
    effect: Option<RawEffectName>,
    #[serde(default, deserialize_with = "null_default")]
    chance: Option<f64>,
    #[serde(default, deserialize_with = "null_default")]
    quantity: Option<f64>,
    #[serde(default, deserialize_with = "null_default")]
    single_target: bool,
    #[serde(default, deserialize_with = "null_default")]
    aoe: bool,
    #[serde(default, deserialize_with = "null_default")]
    self_effect: bool,
    #[serde(default, deserialize_with = "null_default")]
    all: bool,
    #[serde(default, deserialize_with = "null_default")]
    on_death: bool,
    #[serde(default, deserialize_with = "null_default")]
    note: Option<String>,
}

#[derive(Deserialize)]
struct RawEffectName {
    name: String,
}

impl From<RawEffect> for SkillEffect {
    fn from(r: RawEffect) -> Self {
        SkillEffect {
            name: r.effect.map_or(r.name, |e| e.name),
            chance: r.chance,
            quantity: r.quantity,
            single_target: r.single_target,
            aoe: r.aoe,
            self_effect: r.self_effect,
            all: r.all,
            on_death: r.on_death,
            note: r.note,
        }
    }
}

/// Un `null` de l'API vaut la valeur par défaut.
fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

fn decoded_terms<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Vec<Value>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Text(String),
        Terms(Vec<Vec<Value>>),
    }
    match Raw::deserialize(d)? {
        Raw::Terms(t) => Ok(t),
        Raw::Text(t) if t.trim().is_empty() => Ok(Vec::new()),
        Raw::Text(t) => serde_json::from_str(&t).map_err(serde::de::Error::custom),
    }
}

impl Skill {
    /// Nombre de coups, au moins 1.
    pub fn hits(&self) -> u32 {
        self.hits.max(1)
    }

    /// Niveau max : une montée par niveau à partir du niveau 2.
    pub fn max_level(&self) -> u8 {
        u8::try_from(self.upgrades.len() + 1).unwrap_or(u8::MAX)
    }

    /// Σ des montées « Damage +x % » jusqu'au niveau `level` compris, en fraction (0,3 pour +30 %).
    pub fn damage_bonus(&self, level: u8) -> f64 {
        let upgrades = usize::from(level.saturating_sub(1));
        self.upgrades
            .iter()
            .take(upgrades)
            .filter(|u| u.effect.starts_with("Damage"))
            .map(|u| u.amount / 100.0)
            .sum()
    }

    /// Cooldown au niveau max : les montées « Cooltime Turn -1 » en moins (au moins 1 tour).
    pub fn cooltime_at_max(&self) -> Option<u8> {
        let base = self.cooltime?;
        let cut: f64 = self
            .upgrades
            .iter()
            .filter(|u| u.effect.starts_with("Cooltime Turn"))
            .map(|u| u.amount)
            .sum();
        // ponytail: `amount` est toujours entier et positif pour ces montées ; arrondi par sûreté.
        let cut = u8::try_from(cut.round().max(0.0) as u32).unwrap_or(u8::MAX);
        Some(base.saturating_sub(cut).max(1))
    }

    /// La formule décodée, ou la raison pour laquelle elle est refusée.
    pub fn formula(&self) -> Result<Formula, String> {
        Formula::parse(&self.multiplier_formula_raw)
    }
}

// ponytail: recherche linéaire sur ~5 400 skills, une HashMap si ça compte un jour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Skills(pub Vec<Skill>);

impl Skills {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        load_json(path, "Skill cache")
    }

    /// Parcourt toutes les pages de `/api/v2/skills/`.
    pub fn download() -> Result<Self, String> {
        let raw: Vec<Value> = fetch_all(URL)?;
        // ponytail: un skill que SWARFARM donne dans une forme inattendue est écarté sans
        // message ; son monstre n'aura pas de formule pour ce slot. Compter les rejets si ça arrive.
        Ok(Self(
            raw.into_iter()
                .filter_map(|v| serde_json::from_value(v).ok())
                .collect(),
        ))
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), String> {
        save_json(self, path)
    }

    /// Vrai si au moins un skill a des effets : sinon le cache date d'avant leur ajout.
    pub fn has_effects(&self) -> bool {
        self.0.iter().any(|s| !s.effects.is_empty())
    }

    pub fn get(&self, com2us_id: u32) -> Option<&Skill> {
        self.0.iter().find(|s| s.com2us_id == com2us_id)
    }

    /// Les skills d'un monstre (id, niveau) sous leur niveau max : « S3 3/4 », par slot. Un id
    /// absent du cache et un skill sans slot sont ignorés.
    pub fn not_max(&self, levels: &[(u32, u8)]) -> Vec<String> {
        let mut found: Vec<(i8, String)> = levels
            .iter()
            .filter_map(|&(id, level)| {
                let s = self.get(id)?;
                (s.slot > 0 && level < s.max_level())
                    .then(|| (s.slot, format!("S{} {level}/{}", s.slot, s.max_level())))
            })
            .collect();
        found.sort();
        found.into_iter().map(|(_, text)| text).collect()
    }
}

/// Une variable d'une formule SWARFARM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Var {
    Atk,
    Hp,
    Def,
    Spd,
    Level,
    TargetHp,
    TargetDef,
    TargetSpd,
    /// PV actuels de la cible, en fraction de ses PV max (0 à 1).
    TargetCurHpRate,
    /// PV actuels de l'attaquant, en fraction de ses PV max (0 à 1).
    AttackCurHpRate,
    TargetCurHp,
    AttackCurHp,
    /// PV manquants de l'attaquant.
    AttackLossHp,
}

impl Var {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "ATK" => Self::Atk,
            "ATTACK_TOT_HP" => Self::Hp,
            "DEF" => Self::Def,
            "ATTACK_SPEED" => Self::Spd,
            "ATTACK_LV" => Self::Level,
            "TARGET_TOT_HP" => Self::TargetHp,
            "TARGET_DEF" => Self::TargetDef,
            "TARGET_SPEED" => Self::TargetSpd,
            "TARGET_CUR_HP_RATE" => Self::TargetCurHpRate,
            "ATTACK_CUR_HP_RATE" => Self::AttackCurHpRate,
            "TARGET_CUR_HP" => Self::TargetCurHp,
            "ATTACK_CUR_HP" => Self::AttackCurHp,
            "ATTACK_LOSS_HP" => Self::AttackLossHp,
            _ => return None,
        })
    }

    /// Une variable qui n'existe que pendant un combat (PV actuels) : l'optimiseur ne la connaît pas.
    pub fn is_combat(self) -> bool {
        matches!(
            self,
            Self::TargetCurHpRate
                | Self::AttackCurHpRate
                | Self::TargetCurHp
                | Self::AttackCurHp
                | Self::AttackLossHp
        )
    }

    /// Une stat du monstre, que les runes font monter.
    pub fn is_monster_stat(self) -> bool {
        matches!(self, Self::Atk | Self::Hp | Self::Def | Self::Spd)
    }
}

/// Les valeurs des variables : celles du monstre (stats de combat) et celles de la cible.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vars {
    pub atk: f64,
    pub hp: f64,
    pub def: f64,
    pub spd: f64,
    pub level: f64,
    pub target_hp: f64,
    pub target_def: f64,
    pub target_spd: f64,
    /// Variables de combat : taux en fraction de 0 à 1.
    pub target_cur_hp_rate: f64,
    pub attack_cur_hp_rate: f64,
    pub target_cur_hp: f64,
    pub attack_cur_hp: f64,
    pub attack_loss_hp: f64,
}

impl Vars {
    fn get(&self, v: Var) -> f64 {
        match v {
            Var::Atk => self.atk,
            Var::Hp => self.hp,
            Var::Def => self.def,
            Var::Spd => self.spd,
            Var::Level => self.level,
            Var::TargetHp => self.target_hp,
            Var::TargetDef => self.target_def,
            Var::TargetSpd => self.target_spd,
            Var::TargetCurHpRate => self.target_cur_hp_rate,
            Var::AttackCurHpRate => self.attack_cur_hp_rate,
            Var::TargetCurHp => self.target_cur_hp,
            Var::AttackCurHp => self.attack_cur_hp,
            Var::AttackLossHp => self.attack_loss_hp,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
}

impl Op {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "+" => Self::Add,
            "-" => Self::Sub,
            "*" => Self::Mul,
            "/" => Self::Div,
            _ => return None,
        })
    }

    fn apply(self, a: f64, b: f64) -> f64 {
        match self {
            Self::Add => a + b,
            Self::Sub => a - b,
            Self::Mul => a * b,
            Self::Div => a / b,
        }
    }

    fn is_decreasing(self) -> bool {
        matches!(self, Self::Sub | Self::Div)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Operand {
    Num(f64),
    Var(Var),
}

impl Operand {
    fn value(self, vars: &Vars) -> f64 {
        match self {
            Self::Num(n) => n,
            Self::Var(v) => vars.get(v),
        }
    }
}

/// Une suite de `(opérateur, opérande)` évaluée de gauche à droite à partir de 0, le premier
/// opérateur valant `+`.
type Chain<T> = Vec<(Op, T)>;

/// Une formule de `multiplier_formula_raw` : des groupes joints par des opérateurs. Chaque groupe
/// se calcule de gauche à droite, puis les groupes s'enchaînent de gauche à droite, sans priorité
/// (vérifié sur les 3 842 formules lisibles de SWARFARM).
#[derive(Debug, Clone, PartialEq)]
pub struct Formula(Chain<Chain<Operand>>);

fn eval_chain<T>(chain: &Chain<T>, value: impl Fn(&T) -> f64) -> f64 {
    chain
        .iter()
        .fold(0.0, |acc, (op, item)| op.apply(acc, value(item)))
}

impl Formula {
    pub fn eval(&self, vars: &Vars) -> f64 {
        eval_chain(&self.0, |group| {
            eval_chain(group, |operand| operand.value(vars))
        })
    }

    /// Les variables de la formule, sans doublon.
    pub fn vars(&self) -> Vec<Var> {
        let mut out = Vec::new();
        for (_, group) in &self.0 {
            for (_, operand) in group {
                if let Operand::Var(v) = operand
                    && !out.contains(v)
                {
                    out.push(*v);
                }
            }
        }
        out
    }

    /// La formule lit une variable de combat (PV actuels) : l'optimiseur la pose à PV pleins.
    pub fn uses_combat_vars(&self) -> bool {
        self.vars().iter().any(|v| v.is_combat())
    }

    /// Produit de facteurs affines croissants en ATK/PV/DEF/SPD (une constante, une somme affine,
    /// ou un produit d'affines divisé par des constantes) : son logarithme est concave, donc
    /// majoré par sa tangente (borne de la recherche). `false` pour le reste, par exemple
    /// `ATK × SPD + PV`.
    pub fn is_log_concave(&self) -> bool {
        #[derive(Clone, Copy, PartialEq)]
        enum Class {
            Const,
            Affine,
            Product,
            Other,
        }
        fn join(acc: Class, op: Op, rhs: Class) -> Class {
            use Class::*;
            match (op, acc, rhs) {
                (_, Other, _) | (_, _, Other) => Other,
                (Op::Add | Op::Sub, Const, Const) => Const,
                (Op::Add | Op::Sub, Const | Affine, Const | Affine) => Affine,
                (Op::Add | Op::Sub, _, _) => Other,
                (Op::Mul, Const, r) => r,
                (Op::Mul, a, Const) => a,
                (Op::Mul, _, _) => Product,
                (Op::Div, a, Const) => a,
                (Op::Div, _, _) => Other,
            }
        }
        let operand = |o: &Operand| match o {
            Operand::Var(v) if v.is_monster_stat() => Class::Affine,
            // ponytail: les PV actuels et manquants du lanceur suivent ses PV max, mais pas en
            // croissant garanti après un `-` : ni borne tangente (borne du coin seule).
            Operand::Var(Var::AttackCurHp | Var::AttackLossHp) => Class::Other,
            _ => Class::Const,
        };
        let class = self.0.iter().fold(Class::Const, |acc, (op, group)| {
            let g = group
                .iter()
                .fold(Class::Const, |a, (o, x)| join(a, *o, operand(x)));
            join(acc, *op, g)
        });
        class != Class::Other
    }

    /// Décode les termes et refuse ce que la recherche ne sait pas borner : `^`, `FIXED`, une
    /// variable inconnue, ou une stat du monstre après un `-` ou un `/` (dégâts non croissants).
    pub fn parse(terms: &[Vec<Value>]) -> Result<Self, String> {
        let unreadable = || format!("unreadable formula: {}", Value::from(terms.to_vec()));
        if terms.is_empty() {
            return Err("no damage formula".into());
        }
        for token in terms.iter().flatten() {
            match token.as_str() {
                Some("^") => return Err("unsupported formula: power (^)".into()),
                Some("FIXED") => return Err("unsupported formula: fixed damage (FIXED)".into()),
                Some(s) if Op::from_name(s).is_none() && Var::from_name(s).is_none() => {
                    return Err(format!("unsupported formula: variable {s}"));
                }
                _ => {}
            }
        }
        let mut groups = Vec::new();
        let mut join = Some(Op::Add);
        for term in terms {
            if let [single] = &term[..]
                && let Some(op) = single.as_str().and_then(Op::from_name)
            {
                if join.replace(op).is_some() {
                    return Err(unreadable());
                }
                continue;
            }
            let Some(group_op) = join.take() else {
                return Err(unreadable());
            };
            if term.len() % 2 == 0 {
                return Err(unreadable());
            }
            let ops = std::iter::once(Some(Op::Add)).chain(
                term[1..]
                    .iter()
                    .step_by(2)
                    .map(|o| o.as_str().and_then(Op::from_name)),
            );
            let mut group = Vec::new();
            for (op, operand) in ops.zip(term.iter().step_by(2)) {
                let op = op.ok_or_else(unreadable)?;
                let operand = match operand {
                    Value::Number(n) => Operand::Num(n.as_f64().ok_or_else(unreadable)?),
                    Value::String(s) => {
                        let v = Var::from_name(s).ok_or_else(unreadable)?;
                        if v.is_monster_stat() && (op.is_decreasing() || group_op.is_decreasing()) {
                            return Err(format!("non-monotone formula: {s} after a - or a /"));
                        }
                        Operand::Var(v)
                    }
                    _ => return Err(unreadable()),
                };
                group.push((op, operand));
            }
            groups.push((group_op, group));
        }
        if join.is_some() {
            return Err(unreadable());
        }
        Ok(Self(groups))
    }
}
