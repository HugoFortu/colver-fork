//! Erreurs stables renvoyées par la session.

use core::fmt;

use serde::{Deserialize, Serialize};

/// Code d'erreur stable, partagé avec `belote-app`.
///
/// Un code ne contient aucune information privée (main, graine, annonce non
/// révélée). Ajouter un code est compatible ; en renommer un change la version
/// du schéma.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// Le siège qui agit n'est pas le joueur actif.
    NotYourTurn,
    /// L'action est illégale dans l'état courant, ou non représentable par le profil.
    InvalidAction,
    /// L'action n'appartient pas à la phase courante (carte pendant les enchères…).
    WrongPhase,
    /// La révision attendue ne correspond plus à l'état : resynchroniser.
    StaleRevision,
    /// La partie est terminée : plus aucune action de jeu n'est acceptée.
    MatchOver,
    /// Le profil de règles demandé n'est pas pris en charge.
    UnsupportedRuleset,
    /// Snapshot d'une version de format que cette crate ne sait pas lire.
    SnapshotIncompatible,
    /// Snapshot incohérent ou corrompu (mains, journal, scores…).
    InvalidSnapshot,
}

impl ErrorCode {
    pub const ALL: [ErrorCode; 8] = [
        ErrorCode::NotYourTurn,
        ErrorCode::InvalidAction,
        ErrorCode::WrongPhase,
        ErrorCode::StaleRevision,
        ErrorCode::MatchOver,
        ErrorCode::UnsupportedRuleset,
        ErrorCode::SnapshotIncompatible,
        ErrorCode::InvalidSnapshot,
    ];

    /// Le code tel qu'il apparaît dans le JSON (`"NOT_YOUR_TURN"`).
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::NotYourTurn => "NOT_YOUR_TURN",
            ErrorCode::InvalidAction => "INVALID_ACTION",
            ErrorCode::WrongPhase => "WRONG_PHASE",
            ErrorCode::StaleRevision => "STALE_REVISION",
            ErrorCode::MatchOver => "MATCH_OVER",
            ErrorCode::UnsupportedRuleset => "UNSUPPORTED_RULESET",
            ErrorCode::SnapshotIncompatible => "SNAPSHOT_INCOMPATIBLE",
            ErrorCode::InvalidSnapshot => "INVALID_SNAPSHOT",
        }
    }

    /// Message technique fixe, en anglais. L'interface traduit le code, pas le message.
    pub fn message(self) -> &'static str {
        match self {
            ErrorCode::NotYourTurn => "it is not this seat's turn",
            ErrorCode::InvalidAction => "this action is not legal now",
            ErrorCode::WrongPhase => "this action does not belong to the current phase",
            ErrorCode::StaleRevision => "the expected revision is stale; resynchronize",
            ErrorCode::MatchOver => "the match is over",
            ErrorCode::UnsupportedRuleset => "this ruleset is not supported",
            ErrorCode::SnapshotIncompatible => "this snapshot format version is not supported",
            ErrorCode::InvalidSnapshot => "this snapshot is inconsistent or corrupted",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

/// Erreur de session : `{"code":"NOT_YOUR_TURN","message":"…"}`.
///
/// Le message est toujours celui du code : il ne peut donc rien divulguer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionError {
    pub code: ErrorCode,
    pub message: String,
}

impl SessionError {
    pub fn new(code: ErrorCode) -> SessionError {
        SessionError {
            code,
            message: code.message().to_string(),
        }
    }
}

impl From<ErrorCode> for SessionError {
    fn from(code: ErrorCode) -> SessionError {
        SessionError::new(code)
    }
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for SessionError {}
