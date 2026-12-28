//! Profils de règles (`Ruleset`, ticket RUL-01).
//!
//! Un [`Ruleset`] décrit les règles d'un match : un [`Profile`] (famille de jeu,
//! `docs/rules/house-rules.md` §1), les [`Options`] que ce profil autorise, et la
//! composition de politiques qui en découle (donne, enchères, atouts, contrats,
//! légalité, annonces, belote, validation d'objectif, score, fin de match). Il est
//! immuable : on ne l'obtient que par [`Ruleset::new`], qui refuse toute
//! combinaison non prévue avec une erreur explicite.
//!
//! Les politiques couvrent dès maintenant toutes les variantes P0 (TA/SA,
//! générale, annonces, contrée, classique), mais seul `upstream_legacy` est
//! **accepté** tant que les autres profils ne sont pas implémentés. Une extension
//! ajoute le comportement de ses politiques et ses tests ; elle ne refond pas ces
//! types.
//!
//! **Dans `GameState`**, seul un identifiant d'un octet ([`RulesetId`]) est stocké :
//! il désigne les règles de la donne ([`DealRules`]) dans une table statique.
//! `upstream_legacy` vaut 0, la valeur qu'avait l'octet de remplissage qu'il
//! occupe : l'état d'une partie `upstream_legacy` reste identique octet pour octet.
//! La cible de score, qui ne concerne que le match, n'y figure pas.
//!
//! **Empreinte.** [`Ruleset::canonical`] donne une description textuelle stable et
//! complète (profil, révision du profil, options, politiques) ; [`Ruleset::fingerprint`]
//! en est le hachage FNV-1a 64 bits. Elle sert à vérifier qu'un snapshot, un jeu de
//! données ou un modèle a été produit sous les mêmes règles. Ce n'est pas une
//! signature : elle détecte un changement, elle ne protège pas d'une falsification.
//! Quand le comportement d'une politique change pour un profil, on incrémente
//! [`Profile::revision`] : l'empreinte change et les artefacts anciens sont refusés.

use core::fmt;

/// Version du format de [`Ruleset::canonical`].
pub const RULESET_SCHEMA: u32 = 1;

/// Cibles de score proposées par les profils maison (`house-rules.md` §1).
pub const HOUSE_TARGETS: [u16; 5] = [501, 701, 1000, 1500, 2000];
/// Cible par défaut des profils maison.
pub const HOUSE_DEFAULT_TARGET: u16 = 1000;
/// Cible historique de Colver (`match_end::MATCH_TARGET`).
pub const LEGACY_TARGET: u16 = 2000;

/// Famille de règles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Profile {
    /// Colver non modifié : la baseline, bit-identique.
    UpstreamLegacy,
    /// Coinche maison : annonces, TA/SA et générale possibles.
    HouseCoinche,
    /// Contrée maison : score distinct, ni annonces ni TA/SA (ARB-06).
    HouseContree,
    /// Belote classique, donne en deux tours, sans annonces.
    HouseClassic,
    /// Belote classique avec annonces.
    HouseClassicAnnouncements,
}

impl Profile {
    pub const ALL: [Profile; 5] = [
        Profile::UpstreamLegacy,
        Profile::HouseCoinche,
        Profile::HouseContree,
        Profile::HouseClassic,
        Profile::HouseClassicAnnouncements,
    ];

    /// Nom stable, utilisé dans les schémas et les snapshots.
    pub const fn name(self) -> &'static str {
        match self {
            Profile::UpstreamLegacy => "upstream_legacy",
            Profile::HouseCoinche => "house_coinche",
            Profile::HouseContree => "house_contree",
            Profile::HouseClassic => "house_classic",
            Profile::HouseClassicAnnouncements => "house_classic_announcements",
        }
    }

    pub fn from_name(name: &str) -> Option<Profile> {
        Profile::ALL.into_iter().find(|p| p.name() == name)
    }

    /// Révision des règles du profil. À incrémenter quand le comportement d'une
    /// de ses politiques change : l'empreinte change avec elle.
    pub const fn revision(self) -> u32 {
        1
    }

    /// Le moteur sait-il jouer ce profil ? Les autres sont refusés à la construction.
    pub const fn implemented(self) -> bool {
        matches!(self, Profile::UpstreamLegacy)
    }

    /// Indice stable (0–4), utilisé par [`RulesetId`]. Ne jamais renuméroter.
    const fn index(self) -> u8 {
        match self {
            Profile::UpstreamLegacy => 0,
            Profile::HouseCoinche => 1,
            Profile::HouseContree => 2,
            Profile::HouseClassic => 3,
            Profile::HouseClassicAnnouncements => 4,
        }
    }

    const fn from_index(i: u8) -> Option<Profile> {
        match i {
            0 => Some(Profile::UpstreamLegacy),
            1 => Some(Profile::HouseCoinche),
            2 => Some(Profile::HouseContree),
            3 => Some(Profile::HouseClassic),
            4 => Some(Profile::HouseClassicAnnouncements),
            _ => None,
        }
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Options choisies à la création du match. Chaque profil n'en autorise qu'une
/// partie (`house-rules.md` §1.2) ; le reste est refusé, jamais ignoré.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Options {
    /// Suites et carrés (annonces ordinaires ; la belote est à part).
    pub announcements: bool,
    /// Contrats tout-atout et sans-atout.
    pub all_trump_no_trump: bool,
    /// Générale annoncée.
    pub generale: bool,
    /// Score cible du match.
    pub target: u16,
}

impl Options {
    /// Options par défaut d'un profil.
    pub const fn defaults(profile: Profile) -> Options {
        match profile {
            Profile::UpstreamLegacy => Options {
                announcements: false,
                all_trump_no_trump: false,
                generale: false,
                target: LEGACY_TARGET,
            },
            Profile::HouseCoinche => Options {
                announcements: true,
                all_trump_no_trump: true,
                generale: true,
                target: HOUSE_DEFAULT_TARGET,
            },
            Profile::HouseContree => Options {
                announcements: false,
                all_trump_no_trump: false,
                generale: true,
                target: HOUSE_DEFAULT_TARGET,
            },
            Profile::HouseClassic => Options {
                announcements: false,
                all_trump_no_trump: false,
                generale: false,
                target: HOUSE_DEFAULT_TARGET,
            },
            Profile::HouseClassicAnnouncements => Options {
                announcements: true,
                all_trump_no_trump: false,
                generale: false,
                target: HOUSE_DEFAULT_TARGET,
            },
        }
    }
}

/// Distribution des cartes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DealPolicy {
    /// Huit cartes chacun avant les enchères (Colver ; 3 + 2 + 3 en coinche et
    /// contrée, statistiquement équivalent).
    Direct,
    /// Classique : cinq cartes, retourne, complément après la prise.
    TurnUp,
}

/// Déroulement des enchères.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BiddingPolicy {
    /// Enchères historiques de Colver (43 actions).
    Legacy,
    /// Coinche maison (BID-01 à BID-11, ARB-01, ARB-10, ARB-11).
    Coinche,
    /// Contrée maison : mêmes principes, capot à 260.
    Contree,
    /// Classique : prise ou passe en deux tours.
    ClassicTake,
}

impl BiddingPolicy {
    /// Facteur appliqué pour un niveau de contre (`Contract::coinche` : 0, 1, 2), ou
    /// `None` si ce niveau n'existe pas : ×2 puis ×3 sous `upstream_legacy`, ×2 puis ×4
    /// sous tes règles (M du §7) ; la classique ne se contre pas.
    pub const fn multiplier(self, level: u8) -> Option<i16> {
        match (self, level) {
            (_, 0) => Some(1),
            (BiddingPolicy::ClassicTake, _) => None,
            (_, 1) => Some(2),
            (BiddingPolicy::Legacy, 2) => Some(3),
            (BiddingPolicy::Coinche | BiddingPolicy::Contree, 2) => Some(4),
            _ => None,
        }
    }

    /// Valeur d'un capot annoncé : 250, ou 260 en contrée (§3).
    pub const fn capot_value(self) -> u16 {
        match self {
            BiddingPolicy::Contree => 260,
            _ => 250,
        }
    }
}

/// Modes d'atout possibles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrumpModes {
    /// Atout couleur seulement.
    Colour,
    /// Atout couleur, tout-atout et sans-atout.
    ColourAllNo,
}

/// Contrats qui peuvent être demandés.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContractKinds {
    /// Contrats de Colver : points 80–160 et capot.
    Legacy,
    /// Points et capot.
    PointsCapot,
    /// Points, capot et générale.
    PointsCapotGenerale,
    /// Classique : prise d'une couleur, sans valeur annoncée.
    Take,
}

/// Légalité des cartes jouées.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LegalityPolicy {
    /// Règles historiques de Colver.
    Legacy,
    /// Règles maison PLAY-01 à PLAY-09.
    House,
}

/// Annonces ordinaires (suites et carrés).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnnouncementPolicy {
    None,
    /// Suites et carrés (ANN-01 à ANN-06, ARB-02, ARB-03).
    Melds,
}

/// Belote et rebelote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BelotePolicy {
    /// Belote historique de Colver.
    Legacy,
    /// Belote maison (§6, ARB-04).
    House,
}

/// Critère de réussite du contrat, distinct du score crédité.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObjectivePolicy {
    Legacy,
    /// P_T ≥ 82 et P_T + A_T + B_T ≥ C (§7.1).
    Coinche,
    /// P_T + B_T ≥ C (§7.2).
    Contree,
    /// P_T ≥ 82 (§7.3).
    Classic,
}

/// Barème de la donne.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScoringPolicy {
    Legacy,
    Coinche,
    Contree,
    Classic,
}

/// Départage de deux équipes à égalité au-dessus de la cible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TieBreak {
    /// Colver : Nord-Sud gagne.
    NorthSouth,
    /// Maison : vainqueur de la dernière donne (ARB-09).
    LastDealWinner,
}

/// Fin de match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MatchEnd {
    pub target: u16,
    pub tie_break: TieBreak,
}

/// Règles d'une donne : ce que le moteur consulte pendant le jeu, désigné dans
/// `GameState` par un [`RulesetId`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DealRules {
    pub deal: DealPolicy,
    pub bidding: BiddingPolicy,
    pub trumps: TrumpModes,
    pub contracts: ContractKinds,
    pub legality: LegalityPolicy,
    pub announcements: AnnouncementPolicy,
    pub belote: BelotePolicy,
    pub objective: ObjectivePolicy,
    pub scoring: ScoringPolicy,
}

impl DealRules {
    /// Composition des politiques d'un profil et de ses options (déjà validées).
    const fn compose(profile: Profile, announcements: bool, all_trump_no_trump: bool, generale: bool) -> DealRules {
        let announcements = if announcements {
            AnnouncementPolicy::Melds
        } else {
            AnnouncementPolicy::None
        };
        let trumps = if all_trump_no_trump {
            TrumpModes::ColourAllNo
        } else {
            TrumpModes::Colour
        };
        let points = if generale {
            ContractKinds::PointsCapotGenerale
        } else {
            ContractKinds::PointsCapot
        };
        match profile {
            Profile::UpstreamLegacy => DealRules {
                deal: DealPolicy::Direct,
                bidding: BiddingPolicy::Legacy,
                trumps: TrumpModes::Colour,
                contracts: ContractKinds::Legacy,
                legality: LegalityPolicy::Legacy,
                announcements: AnnouncementPolicy::None,
                belote: BelotePolicy::Legacy,
                objective: ObjectivePolicy::Legacy,
                scoring: ScoringPolicy::Legacy,
            },
            Profile::HouseCoinche => DealRules {
                deal: DealPolicy::Direct,
                bidding: BiddingPolicy::Coinche,
                trumps,
                contracts: points,
                legality: LegalityPolicy::House,
                announcements,
                belote: BelotePolicy::House,
                objective: ObjectivePolicy::Coinche,
                scoring: ScoringPolicy::Coinche,
            },
            Profile::HouseContree => DealRules {
                deal: DealPolicy::Direct,
                bidding: BiddingPolicy::Contree,
                trumps,
                contracts: points,
                legality: LegalityPolicy::House,
                announcements,
                belote: BelotePolicy::House,
                objective: ObjectivePolicy::Contree,
                scoring: ScoringPolicy::Contree,
            },
            Profile::HouseClassic | Profile::HouseClassicAnnouncements => DealRules {
                deal: DealPolicy::TurnUp,
                bidding: BiddingPolicy::ClassicTake,
                trumps,
                contracts: ContractKinds::Take,
                legality: LegalityPolicy::House,
                announcements,
                belote: BelotePolicy::House,
                objective: ObjectivePolicy::Classic,
                scoring: ScoringPolicy::Classic,
            },
        }
    }
}

/// Identifiant compact des règles de la donne, stocké dans `GameState`.
///
/// Codage stable : `indice du profil × 8 + annonces + 2 × TA/SA + 4 × générale`.
/// `upstream_legacy` vaut 0. Un octet qui ne désigne aucune combinaison valide
/// (état reçu en octets bruts, par exemple) n'a pas de règles : [`RulesetId::rules`]
/// renvoie `None`, sans comportement indéfini.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct RulesetId(u8);

/// Nombre d'identifiants couverts par la table (5 profils × 8 combinaisons d'options).
const ID_SPACE: usize = 40;

static DEAL_RULES: [Option<DealRules>; ID_SPACE] = {
    let mut table = [None; ID_SPACE];
    let mut i = 0;
    while i < ID_SPACE {
        table[i] = decode(i as u8);
        i += 1;
    }
    table
};

const fn decode(id: u8) -> Option<DealRules> {
    let Some(profile) = Profile::from_index(id >> 3) else {
        return None;
    };
    let (announcements, all_trump_no_trump, generale) = (id & 1 != 0, id & 2 != 0, id & 4 != 0);
    if !options_allowed(profile, announcements, all_trump_no_trump, generale) {
        return None;
    }
    Some(DealRules::compose(profile, announcements, all_trump_no_trump, generale))
}

impl RulesetId {
    pub const UPSTREAM_LEGACY: RulesetId = RulesetId(0);

    pub const fn as_u8(self) -> u8 {
        self.0
    }

    /// Depuis un octet brut (état reçu en octets, par exemple). Rien n'est vérifié
    /// ici : [`RulesetId::rules`] dit si l'octet désigne des règles.
    pub const fn from_raw(raw: u8) -> RulesetId {
        RulesetId(raw)
    }

    /// Règles de la donne désignées par cet identifiant, ou `None` s'il n'en désigne aucune.
    #[inline]
    pub fn rules(self) -> Option<&'static DealRules> {
        DEAL_RULES.get(self.0 as usize).and_then(Option::as_ref)
    }

    /// Profil désigné, ou `None`.
    pub fn profile(self) -> Option<Profile> {
        self.rules().and(Profile::from_index(self.0 >> 3))
    }
}

/// Combinaisons d'options permises par profil (`house-rules.md` §1.2).
const fn options_allowed(profile: Profile, announcements: bool, all_trump_no_trump: bool, generale: bool) -> bool {
    match profile {
        Profile::UpstreamLegacy | Profile::HouseClassic => !announcements && !all_trump_no_trump && !generale,
        Profile::HouseCoinche => true,
        Profile::HouseContree => !announcements && !all_trump_no_trump,
        Profile::HouseClassicAnnouncements => announcements && !all_trump_no_trump && !generale,
    }
}

/// Refus de construire un [`Ruleset`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RulesetError {
    /// Nom de profil inconnu.
    UnknownProfile(String),
    /// Option que ce profil ne permet pas (ou qu'il impose).
    UnsupportedOption { profile: Profile, option: &'static str },
    /// Score cible que ce profil ne propose pas.
    UnsupportedTarget { profile: Profile, target: u16 },
    /// Profil défini mais pas encore implémenté par le moteur.
    NotImplemented(Profile),
}

impl fmt::Display for RulesetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RulesetError::UnknownProfile(name) => write!(f, "unknown ruleset profile {name:?}"),
            RulesetError::UnsupportedOption { profile, option } => {
                write!(f, "profile {profile} does not allow this value of option {option:?}")
            }
            RulesetError::UnsupportedTarget { profile, target } => {
                write!(f, "profile {profile} does not offer target score {target}")
            }
            RulesetError::NotImplemented(profile) => write!(f, "profile {profile} is not implemented yet"),
        }
    }
}

impl std::error::Error for RulesetError {}

/// Règles d'un match : profil, options et politiques. Immuable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ruleset {
    profile: Profile,
    options: Options,
    rules: DealRules,
    match_end: MatchEnd,
}

impl Ruleset {
    /// Le profil historique de Colver.
    pub const UPSTREAM_LEGACY: Ruleset = Ruleset {
        profile: Profile::UpstreamLegacy,
        options: Options::defaults(Profile::UpstreamLegacy),
        rules: DealRules::compose(Profile::UpstreamLegacy, false, false, false),
        match_end: MatchEnd {
            target: LEGACY_TARGET,
            tie_break: TieBreak::NorthSouth,
        },
    };

    /// Construit les règles d'un match. Refuse une combinaison que le profil ne
    /// prévoit pas, puis un profil que le moteur ne sait pas encore jouer.
    pub fn new(profile: Profile, options: Options) -> Result<Ruleset, RulesetError> {
        let ruleset = Ruleset::check(profile, options)?;
        if !profile.implemented() {
            return Err(RulesetError::NotImplemented(profile));
        }
        Ok(ruleset)
    }

    /// Le profil avec ses options par défaut.
    pub fn for_profile(profile: Profile) -> Result<Ruleset, RulesetError> {
        Ruleset::new(profile, Options::defaults(profile))
    }

    /// Comme [`Ruleset::for_profile`], depuis le nom du profil.
    pub fn from_name(name: &str) -> Result<Ruleset, RulesetError> {
        let profile = Profile::from_name(name).ok_or_else(|| RulesetError::UnknownProfile(name.to_string()))?;
        Ruleset::for_profile(profile)
    }

    /// Règles pour **évaluer** un profil hors partie (arène, mesures du moteur) : la
    /// combinaison est validée comme par [`Ruleset::new`], mais le profil n'a pas à être
    /// ouvert. Une partie passe toujours par `new`, qui refuse les profils pas encore
    /// terminés : la session et l'application n'en voient aucun avant la fin du
    /// développement. Ce que le moteur ne sait pas encore jouer d'un profil (annonces,
    /// TA/SA, générale) n'apparaît simplement pas dans la donne : à l'appelant de ne
    /// demander que les options qu'il veut mesurer.
    pub fn for_evaluation(profile: Profile, options: Options) -> Result<Ruleset, RulesetError> {
        Ruleset::check(profile, options)
    }

    /// Validation de la combinaison, sans exiger que le profil soit implémenté. Les
    /// tests du moteur s'en servent pour exercer une politique avant que son profil
    /// soit accepté par [`Ruleset::new`].
    pub(crate) fn check(profile: Profile, options: Options) -> Result<Ruleset, RulesetError> {
        let Options {
            announcements,
            all_trump_no_trump,
            generale,
            target,
        } = options;
        if !options_allowed(profile, announcements, false, false) {
            return Err(RulesetError::UnsupportedOption {
                profile,
                option: "announcements",
            });
        }
        if all_trump_no_trump && !options_allowed(profile, announcements, true, false) {
            return Err(RulesetError::UnsupportedOption {
                profile,
                option: "all_trump_no_trump",
            });
        }
        if generale && !options_allowed(profile, announcements, false, true) {
            return Err(RulesetError::UnsupportedOption {
                profile,
                option: "generale",
            });
        }
        if !options_allowed(profile, announcements, all_trump_no_trump, generale) {
            return Err(RulesetError::UnsupportedOption {
                profile,
                option: "combination",
            });
        }
        let (target_ok, tie_break) = match profile {
            Profile::UpstreamLegacy => (target == LEGACY_TARGET, TieBreak::NorthSouth),
            _ => (HOUSE_TARGETS.contains(&target), TieBreak::LastDealWinner),
        };
        if !target_ok {
            return Err(RulesetError::UnsupportedTarget { profile, target });
        }
        Ok(Ruleset {
            profile,
            options,
            rules: DealRules::compose(profile, announcements, all_trump_no_trump, generale),
            match_end: MatchEnd { target, tie_break },
        })
    }

    pub fn profile(&self) -> Profile {
        self.profile
    }

    pub fn options(&self) -> Options {
        self.options
    }

    /// Règles de la donne.
    pub fn rules(&self) -> &DealRules {
        &self.rules
    }

    pub fn match_end(&self) -> MatchEnd {
        self.match_end
    }

    /// Identifiant à placer dans `GameState`.
    pub fn id(&self) -> RulesetId {
        let o = self.options;
        RulesetId(
            self.profile.index() * 8
                + u8::from(o.announcements)
                + 2 * u8::from(o.all_trump_no_trump)
                + 4 * u8::from(o.generale),
        )
    }

    /// Description canonique : une ligne `clé=valeur` par élément, dans un ordre fixe.
    pub fn canonical(&self) -> String {
        let o = self.options;
        let r = self.rules;
        let lines: [(&str, String); 17] = [
            ("schema", RULESET_SCHEMA.to_string()),
            ("profile", self.profile.name().to_string()),
            ("profile_revision", self.profile.revision().to_string()),
            ("target", o.target.to_string()),
            ("option.announcements", o.announcements.to_string()),
            ("option.all_trump_no_trump", o.all_trump_no_trump.to_string()),
            ("option.generale", o.generale.to_string()),
            ("deal", snake(&r.deal)),
            ("bidding", snake(&r.bidding)),
            ("trumps", snake(&r.trumps)),
            ("contracts", snake(&r.contracts)),
            ("legality", snake(&r.legality)),
            ("announcements", snake(&r.announcements)),
            ("belote", snake(&r.belote)),
            ("objective", snake(&r.objective)),
            ("scoring", snake(&r.scoring)),
            ("tie_break", snake(&self.match_end.tie_break)),
        ];
        let mut out = String::from("colver-ruleset\n");
        for (key, value) in lines {
            out.push_str(key);
            out.push('=');
            out.push_str(&value);
            out.push('\n');
        }
        out
    }

    /// Empreinte de [`Ruleset::canonical`] : FNV-1a 64 bits, 16 chiffres hexadécimaux.
    pub fn fingerprint(&self) -> String {
        format!("{:016x}", fnv1a64(self.canonical().as_bytes()))
    }
}

/// Nom `snake_case` d'une variante, depuis son `Debug` (`ColourAllNo` → `colour_all_no`).
fn snake(value: &impl fmt::Debug) -> String {
    let mut out = String::new();
    for (i, c) in format!("{value:?}").chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_options() -> impl Iterator<Item = (bool, bool, bool)> {
        (0..8u8).map(|b| (b & 1 != 0, b & 2 != 0, b & 4 != 0))
    }

    fn with(profile: Profile, (announcements, all_trump_no_trump, generale): (bool, bool, bool)) -> Options {
        Options {
            announcements,
            all_trump_no_trump,
            generale,
            ..Options::defaults(profile)
        }
    }

    #[test]
    fn only_upstream_legacy_is_accepted() {
        assert_eq!(Ruleset::from_name("upstream_legacy"), Ok(Ruleset::UPSTREAM_LEGACY));
        for profile in Profile::ALL.into_iter().skip(1) {
            assert_eq!(Ruleset::for_profile(profile), Err(RulesetError::NotImplemented(profile)));
            assert_eq!(Ruleset::from_name(profile.name()), Err(RulesetError::NotImplemented(profile)));
        }
        assert_eq!(
            Ruleset::from_name("house_belote"),
            Err(RulesetError::UnknownProfile("house_belote".into()))
        );
    }

    /// L'évaluation accepte les profils fermés, avec la même validation des options ;
    /// une partie (`new`) les refuse toujours.
    #[test]
    fn evaluation_accepts_closed_profiles_but_new_still_refuses_them() {
        let colour_only = Options { announcements: false, all_trump_no_trump: false, generale: false, ..Options::defaults(Profile::HouseCoinche) };
        let r = Ruleset::for_evaluation(Profile::HouseCoinche, colour_only).unwrap();
        assert_eq!(r.id().as_u8(), 8);
        assert_eq!(r.rules().legality, LegalityPolicy::House);
        assert_eq!(r.match_end().target, HOUSE_DEFAULT_TARGET);
        assert_eq!(Ruleset::new(Profile::HouseCoinche, colour_only), Err(RulesetError::NotImplemented(Profile::HouseCoinche)));
        let bad = Options { announcements: true, ..Options::defaults(Profile::HouseContree) };
        assert!(matches!(Ruleset::for_evaluation(Profile::HouseContree, bad), Err(RulesetError::UnsupportedOption { .. })));
        assert_eq!(
            Ruleset::for_evaluation(Profile::UpstreamLegacy, Options::defaults(Profile::UpstreamLegacy)),
            Ok(Ruleset::UPSTREAM_LEGACY)
        );
    }

    #[test]
    fn default_options_of_every_profile_are_valid() {
        for profile in Profile::ALL {
            let ruleset = Ruleset::check(profile, Options::defaults(profile)).unwrap();
            assert_eq!(ruleset.id().profile(), Some(profile));
            assert_eq!(Profile::from_name(profile.name()), Some(profile));
        }
    }

    /// Combinaisons du §1.2 du règlement : chaque profil, chaque option.
    #[test]
    fn unplanned_combinations_are_rejected() {
        let expect = |profile: Profile, ok: &dyn Fn(bool, bool, bool) -> bool| {
            for o in all_options() {
                let result = Ruleset::check(profile, with(profile, o));
                assert_eq!(result.is_ok(), ok(o.0, o.1, o.2), "{profile} {o:?}: {result:?}");
                if let Err(e) = result {
                    assert!(matches!(e, RulesetError::UnsupportedOption { .. }), "{e}");
                }
            }
        };
        expect(Profile::UpstreamLegacy, &|a, t, g| !a && !t && !g);
        expect(Profile::HouseCoinche, &|_, _, _| true);
        expect(Profile::HouseContree, &|a, t, _| !a && !t);
        expect(Profile::HouseClassic, &|a, t, g| !a && !t && !g);
        expect(Profile::HouseClassicAnnouncements, &|a, t, g| a && !t && !g);

        // Le refus est explicite et nomme l'option.
        let err = Ruleset::new(Profile::HouseClassic, with(Profile::HouseClassic, (false, true, false)));
        assert_eq!(
            err,
            Err(RulesetError::UnsupportedOption {
                profile: Profile::HouseClassic,
                option: "all_trump_no_trump"
            })
        );
        assert!(err.unwrap_err().to_string().contains("all_trump_no_trump"));
    }

    #[test]
    fn target_scores_are_those_of_the_profile() {
        for profile in Profile::ALL {
            for target in [0, 500, 501, 701, 1000, 1001, 1500, 2000, 3000] {
                let options = Options {
                    target,
                    ..Options::defaults(profile)
                };
                let allowed = match profile {
                    Profile::UpstreamLegacy => target == 2000,
                    _ => HOUSE_TARGETS.contains(&target),
                };
                match Ruleset::check(profile, options) {
                    Ok(r) => {
                        assert!(allowed, "{profile} {target}");
                        assert_eq!(r.match_end().target, target);
                    }
                    Err(e) => {
                        assert!(!allowed, "{profile} {target}");
                        assert_eq!(e, RulesetError::UnsupportedTarget { profile, target });
                    }
                }
            }
        }
        assert_eq!(Options::defaults(Profile::HouseCoinche).target, 1000);
        assert_eq!(Ruleset::UPSTREAM_LEGACY.match_end().target as i32, crate::match_end::MATCH_TARGET);
    }

    /// Identifiant compact : unique, stable, et `upstream_legacy` vaut l'ancien octet de remplissage.
    #[test]
    fn ids_point_to_the_static_table() {
        assert_eq!(Ruleset::UPSTREAM_LEGACY.id(), RulesetId::UPSTREAM_LEGACY);
        assert_eq!(RulesetId::UPSTREAM_LEGACY.as_u8(), 0);
        assert_eq!(RulesetId::default(), RulesetId::UPSTREAM_LEGACY);
        let mut valid = 0;
        for profile in Profile::ALL {
            for o in all_options() {
                if let Ok(r) = Ruleset::check(profile, with(profile, o)) {
                    assert_eq!(r.id().rules(), Some(r.rules()), "{profile} {o:?}");
                    assert_eq!(r.id().profile(), Some(profile));
                    valid += 1;
                }
            }
        }
        let table = (0..=u8::MAX).filter(|&b| RulesetId(b).rules().is_some()).count();
        assert_eq!(table, valid);
        assert_eq!(valid, 1 + 8 + 2 + 1 + 1);
        assert_eq!(RulesetId(255).rules(), None);
        assert_eq!(RulesetId(255).profile(), None);
        assert_eq!(RulesetId(1).rules(), None, "upstream_legacy n'a pas d'option");
    }

    #[test]
    fn legacy_rules_are_the_historical_policies() {
        let r = Ruleset::UPSTREAM_LEGACY;
        assert_eq!(
            *r.rules(),
            DealRules {
                deal: DealPolicy::Direct,
                bidding: BiddingPolicy::Legacy,
                trumps: TrumpModes::Colour,
                contracts: ContractKinds::Legacy,
                legality: LegalityPolicy::Legacy,
                announcements: AnnouncementPolicy::None,
                belote: BelotePolicy::Legacy,
                objective: ObjectivePolicy::Legacy,
                scoring: ScoringPolicy::Legacy,
            }
        );
        assert_eq!(r.match_end().tie_break, TieBreak::NorthSouth);
    }

    /// Empreinte stable : une valeur figée par profil. Si l'un de ces tests échoue,
    /// les règles d'un profil ont changé : c'est voulu seulement si sa révision
    /// (`Profile::revision`) a été incrémentée, ce qui périme ses snapshots, données
    /// et modèles.
    #[test]
    fn canonical_form_and_fingerprint_are_stable() {
        assert_eq!(
            Ruleset::UPSTREAM_LEGACY.canonical(),
            "colver-ruleset\n\
             schema=1\n\
             profile=upstream_legacy\n\
             profile_revision=1\n\
             target=2000\n\
             option.announcements=false\n\
             option.all_trump_no_trump=false\n\
             option.generale=false\n\
             deal=direct\n\
             bidding=legacy\n\
             trumps=colour\n\
             contracts=legacy\n\
             legality=legacy\n\
             announcements=none\n\
             belote=legacy\n\
             objective=legacy\n\
             scoring=legacy\n\
             tie_break=north_south\n"
        );
        let pinned = [
            (Profile::UpstreamLegacy, "e51537addf751998"),
            (Profile::HouseCoinche, "cfbb0e29ab523cba"),
            (Profile::HouseContree, "03c663efb685d9df"),
            (Profile::HouseClassic, "d69c13718215d4e0"),
            (Profile::HouseClassicAnnouncements, "268a22500f4aebcf"),
        ];
        for (profile, expected) in pinned {
            let r = Ruleset::check(profile, Options::defaults(profile)).unwrap();
            assert_eq!(r.fingerprint(), expected, "{profile}");
        }
    }

    #[test]
    fn every_choice_changes_the_fingerprint() {
        let mut seen = std::collections::HashSet::new();
        for profile in Profile::ALL {
            for o in all_options() {
                for target in HOUSE_TARGETS {
                    let options = Options { target, ..with(profile, o) };
                    if let Ok(r) = Ruleset::check(profile, options) {
                        assert_eq!(r.fingerprint().len(), 16);
                        assert!(seen.insert(r.fingerprint()), "collision {profile} {options:?}");
                    }
                }
            }
        }
        assert_eq!(seen.len(), 1 + (8 + 2 + 1 + 1) * HOUSE_TARGETS.len());
    }

    #[test]
    fn fnv1a64_matches_reference_values() {
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a64(b"foobar"), 0x8594_4171_f739_67e8);
    }
}
