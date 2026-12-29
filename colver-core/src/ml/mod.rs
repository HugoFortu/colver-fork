//! Schémas d'apprentissage versionnés et manifeste des poids (ML-02).
//!
//! - [`schema`] nomme et dimensionne chaque observation et chaque espace d'actions.
//!   Un modèle déclare les siens dans son manifeste ; rien n'est plus deviné d'après la
//!   taille d'un fichier pour ces formats.
//! - [`play_obs`] : l'observation de jeu de la carte `play_v2`, commune à tous les profils
//!   (le profil et ses options en font partie). Elle ne lit que ce que le joueur sait à table.
//! - [`manifest`] : le manifeste qui accompagne un fichier de poids (profils, schémas,
//!   architecture, empreinte), et sa vérification au chargement.
//!
//! Les anciens formats (observations de 411/415 nombres, enchères 108–117) restent lus
//! comme avant, par la taille de leur fichier, sous `upstream_legacy` seulement.

pub mod manifest;
pub mod play_obs;
pub mod schema;
