//! Configuration éditable : lecture de `config.toml`, opérations sur la liste
//! blanche des projets et sur les personnages, réécriture complète du fichier.
//! Voir la spec, sections 15, 16 et 18.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use crate::chemins::resoudre;
use crate::config::{
    Config, NOM_PACK_LIVRE, Pack, alias_valide, nom_affiche, pack_livre, resoudre_entree,
    url_valide, valider,
};
use crate::installation::ecrire_fichier_atomique;
use crate::sessions::Humeur;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErreurEdition {
    DejaPresent,
    NomInvalide,
    ConfigInvalide,
    LienSymbolique,
    Ecriture,
    ProjetAbsent,
    DossierTropLarge,
    PersonnageExistant,
    AdresseInvalide,
    PersonnageAbsent,
}

impl ErreurEdition {
    /// Texte de l'alerte (spec 15.2 et 16.6) ; `ProjetAbsent` et
    /// `PersonnageAbsent` ne s'affichent pas.
    pub fn message(self) -> Option<&'static str> {
        match self {
            ErreurEdition::DejaPresent => Some("Ce dossier est déjà dans la liste."),
            ErreurEdition::NomInvalide => {
                Some("Nom invalide : 1 à 32 caractères, sans caractère de contrôle.")
            }
            ErreurEdition::ConfigInvalide => {
                Some("config.toml est invalide : corrige-la avant de modifier les projets.")
            }
            ErreurEdition::LienSymbolique => {
                Some("config.toml est un lien symbolique : modifie-la à la main.")
            }
            ErreurEdition::Ecriture => Some("Impossible d'écrire config.toml (voir le journal)."),
            ErreurEdition::DossierTropLarge => {
                Some("Choisis un dossier de projet, pas la racine ni le dossier personnel.")
            }
            ErreurEdition::PersonnageExistant => Some("Ce personnage existe déjà."),
            ErreurEdition::AdresseInvalide => Some(
                "Adresse invalide : elle doit commencer par https:// et faire au plus 256 caractères.",
            ),
            ErreurEdition::ProjetAbsent | ErreurEdition::PersonnageAbsent => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjetAffiche {
    pub nom: String,
    /// Chemin tel qu'écrit dans `config.toml` : la clé d'identité.
    pub chemin: String,
    /// Chemin à montrer : `~/…` sous le dossier personnel.
    pub chemin_affiche: String,
}

#[derive(Clone, Debug)]
struct Entree {
    /// Chaîne telle qu'écrite dans `autorises`.
    forme: String,
    resolu: PathBuf,
    alias: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ConfigEditable {
    client_id: Option<toml::Value>,
    inactif_apres_min: Option<toml::Value>,
    masquer_apres_min: Option<toml::Value>,
    rotation_s: Option<toml::Value>,
    entrees: Vec<Entree>,
    personnage: Option<String>,
    personnages: BTreeMap<String, Pack>,
}

/// Dernier élément du chemin résolu.
pub fn nom_dossier(dossier: &Path) -> String {
    let resolu = resoudre(dossier, false).unwrap_or_else(|_| dossier.to_path_buf());
    resolu
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Adresse saisie, rognée, si `url_valide` l'accepte.
pub fn adresse_saisie(saisi: &str) -> Result<String, ErreurEdition> {
    let adresse = saisi.trim();
    if url_valide(adresse) {
        Ok(adresse.to_string())
    } else {
        Err(ErreurEdition::AdresseInvalide)
    }
}

/// Forme écrite dans `config.toml` : `~/reste` sous `home`, sinon le chemin
/// absolu, sans `/` final (sauf pour `/`).
pub fn forme_ecrite(dossier: &Path, home: Option<&OsStr>) -> String {
    let brut = dossier.to_string_lossy();
    let sans_final = match brut.trim_end_matches('/') {
        "" if brut.starts_with('/') => "/",
        s => s,
    };
    if let Some(h) = home {
        let h = h.to_string_lossy();
        let h = h.trim_end_matches('/');
        if !h.is_empty() {
            if sans_final == h {
                return "~".to_string();
            }
            if let Some(reste) = sans_final.strip_prefix(h)
                && reste.starts_with('/')
            {
                return format!("~{reste}");
            }
        }
    }
    sans_final.to_string()
}

/// Chaîne TOML de base `"…"`, toujours la même forme : `\\`, `\"` et tout
/// caractère de contrôle en `\uXXXX`.
fn cle_toml(s: &str) -> String {
    let mut sortie = String::with_capacity(s.len() + 2);
    sortie.push('"');
    for c in s.chars() {
        match c {
            '\\' => sortie.push_str("\\\\"),
            '"' => sortie.push_str("\\\""),
            c if c.is_control() => sortie.push_str(&format!("\\u{:04X}", c as u32)),
            c => sortie.push(c),
        }
    }
    sortie.push('"');
    sortie
}

/// `/` et le dossier personnel (chemins résolus) sont trop larges pour un projet.
fn trop_large(resolu: &Path, home: Option<&OsStr>) -> bool {
    resolu == Path::new("/")
        || home
            .and_then(|h| resoudre(Path::new(h), false).ok())
            .is_some_and(|h| h == resolu)
}

impl ConfigEditable {
    pub fn lire(chemin: &Path, home: Option<&OsStr>) -> Result<Self, ErreurEdition> {
        match fs::symlink_metadata(chemin) {
            Ok(m) if m.file_type().is_symlink() => return Err(ErreurEdition::LienSymbolique),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ConfigEditable {
                    client_id: None,
                    inactif_apres_min: None,
                    masquer_apres_min: None,
                    rotation_s: None,
                    entrees: Vec::new(),
                    personnage: None,
                    personnages: BTreeMap::new(),
                });
            }
            Err(_) => return Err(ErreurEdition::ConfigInvalide),
        }
        let texte = fs::read_to_string(chemin).map_err(|_| ErreurEdition::ConfigInvalide)?;
        let brut = texte
            .parse::<toml::Table>()
            .map_err(|_| ErreurEdition::ConfigInvalide)?;
        let config = valider(&brut, home).map_err(|_| ErreurEdition::ConfigInvalide)?;
        let formes: Vec<&str> = brut
            .get("projets")
            .and_then(|p| p.get("autorises"))
            .and_then(toml::Value::as_array)
            .map(|liste| liste.iter().filter_map(toml::Value::as_str).collect())
            .unwrap_or_default();
        let entrees = formes
            .into_iter()
            .zip(config.projets_autorises)
            .map(|(forme, resolu)| Entree {
                forme: forme.to_string(),
                alias: config.alias.get(&resolu).cloned(),
                resolu,
            })
            .collect();
        Ok(ConfigEditable {
            client_id: brut.get("client_id").cloned(),
            inactif_apres_min: brut.get("inactif_apres_min").cloned(),
            masquer_apres_min: brut.get("masquer_apres_min").cloned(),
            rotation_s: brut.get("rotation_s").cloned(),
            entrees,
            personnage: config.personnage,
            personnages: config.personnages,
        })
    }

    /// Alias par chemin résolu, pour l'aide commune de nom affiché.
    fn alias_par_chemin(&self) -> BTreeMap<PathBuf, String> {
        self.entrees
            .iter()
            .filter_map(|e| Some((e.resolu.clone(), e.alias.clone()?)))
            .collect()
    }

    pub fn affiches(&self, home: Option<&OsStr>) -> Vec<ProjetAffiche> {
        let alias = self.alias_par_chemin();
        let mut liste: Vec<ProjetAffiche> = self
            .entrees
            .iter()
            .map(|e| ProjetAffiche {
                nom: nom_affiche(&e.resolu, &alias),
                chemin: e.forme.clone(),
                chemin_affiche: forme_ecrite(Path::new(&e.forme), home),
            })
            .collect();
        liste.sort_by_key(|p| p.nom.to_lowercase());
        liste
    }

    pub fn nom_affiche(&self, chemin: &str) -> Option<String> {
        self.entrees
            .iter()
            .find(|e| e.forme == chemin)
            .map(|e| nom_affiche(&e.resolu, &self.alias_par_chemin()))
    }

    pub fn contient(&self, dossier: &Path, home: Option<&OsStr>) -> bool {
        resoudre_entree(&forme_ecrite(dossier, home), home)
            .is_ok_and(|r| self.entrees.iter().any(|e| e.resolu == r))
    }

    pub fn ajouter(
        &mut self,
        dossier: &Path,
        saisi: &str,
        home: Option<&OsStr>,
    ) -> Result<(), ErreurEdition> {
        let forme = forme_ecrite(dossier, home);
        let resolu = resoudre_entree(&forme, home).map_err(|_| ErreurEdition::ProjetAbsent)?;
        if trop_large(&resolu, home) {
            return Err(ErreurEdition::DossierTropLarge);
        }
        if self.entrees.iter().any(|e| e.resolu == resolu) {
            return Err(ErreurEdition::DejaPresent);
        }
        let alias = alias_saisi(saisi, &resolu)?;
        self.entrees.push(Entree {
            forme,
            resolu,
            alias,
        });
        Ok(())
    }

    pub fn renommer(&mut self, chemin: &str, saisi: &str) -> Result<(), ErreurEdition> {
        let i = self.position(chemin)?;
        let alias = alias_saisi(saisi, &self.entrees[i].resolu)?;
        self.entrees[i].alias = alias;
        Ok(())
    }

    pub fn changer_dossier(
        &mut self,
        chemin: &str,
        nouveau: &Path,
        home: Option<&OsStr>,
    ) -> Result<(), ErreurEdition> {
        let i = self.position(chemin)?;
        let forme = forme_ecrite(nouveau, home);
        let resolu = resoudre_entree(&forme, home).map_err(|_| ErreurEdition::ProjetAbsent)?;
        if trop_large(&resolu, home) {
            return Err(ErreurEdition::DossierTropLarge);
        }
        if self.entrees.iter().any(|e| e.resolu == resolu) {
            return Err(ErreurEdition::DejaPresent);
        }
        self.entrees[i].forme = forme;
        self.entrees[i].resolu = resolu;
        Ok(())
    }

    pub fn retirer(&mut self, chemin: &str) -> Result<(), ErreurEdition> {
        let i = self.position(chemin)?;
        self.entrees.remove(i);
        Ok(())
    }

    /// Noms des packs du fichier et du pack livré (une seule ligne s'il y est déjà),
    /// triés sans tenir compte de la casse, puis par nom exact (spec 18.5).
    pub fn personnages(&self) -> Vec<String> {
        let mut noms: Vec<String> = self.personnages.keys().cloned().collect();
        if !self.personnages.contains_key(NOM_PACK_LIVRE) {
            noms.push(NOM_PACK_LIVRE.to_string());
        }
        noms.sort_by_cached_key(|n| (n.to_lowercase(), n.clone()));
        noms
    }

    pub fn personnage_actif(&self) -> Option<&str> {
        self.personnage.as_deref()
    }

    /// Nom saisi, rogné, s'il peut nommer un nouveau pack. Le nom du pack livré n'est
    /// jamais libre : le menu l'affiche toujours (spec 18.5).
    pub fn nom_personnage_libre(&self, saisi: &str) -> Result<String, ErreurEdition> {
        let nom = saisi.trim();
        if !alias_valide(nom) {
            Err(ErreurEdition::NomInvalide)
        } else if nom == NOM_PACK_LIVRE || self.personnages.contains_key(nom) {
            Err(ErreurEdition::PersonnageExistant)
        } else {
            Ok(nom.to_string())
        }
    }

    /// Rend `false` si `nom` est déjà le personnage actif : rien à écrire.
    /// Le pack livré, absent du fichier, y est recopié depuis le modèle ; celui du
    /// fichier n'est jamais remplacé (spec 18.5).
    pub fn choisir_personnage(&mut self, nom: Option<&str>) -> Result<bool, ErreurEdition> {
        if nom == self.personnage_actif() {
            return Ok(false);
        }
        if let Some(n) = nom.filter(|n| !self.personnages.contains_key(*n)) {
            if n != NOM_PACK_LIVRE {
                return Err(ErreurEdition::PersonnageAbsent);
            }
            self.personnages.insert(n.to_string(), pack_livre());
        }
        self.personnage = nom.map(str::to_string);
        Ok(true)
    }

    /// Nouveau pack avec la seule clé `defaut`, qui devient actif.
    pub fn ajouter_personnage(
        &mut self,
        saisi_nom: &str,
        saisi_adresse: &str,
    ) -> Result<(), ErreurEdition> {
        let nom = self.nom_personnage_libre(saisi_nom)?;
        let pack = Pack {
            defaut: Some(adresse_saisie(saisi_adresse)?),
            ..Pack::default()
        };
        self.personnages.insert(nom.clone(), pack);
        self.personnage = Some(nom);
        Ok(())
    }

    fn position(&self, chemin: &str) -> Result<usize, ErreurEdition> {
        self.entrees
            .iter()
            .position(|e| e.forme == chemin)
            .ok_or(ErreurEdition::ProjetAbsent)
    }

    /// Texte complet de `config.toml`.
    pub fn rendre(&self) -> String {
        let texte = |v: &Option<toml::Value>, defaut: &str| {
            v.as_ref()
                .map_or_else(|| defaut.to_string(), |v| v.to_string())
        };
        let mut s = String::new();
        s.push_str("# Configuration de discord-rich-claude.\n");
        s.push_str(
            "# ID de l'application Discord : Developer Portal > General Information > Application ID.\n",
        );
        s.push_str(&format!("client_id = {}\n", texte(&self.client_id, "\"\"")));
        s.push_str(&format!(
            "inactif_apres_min = {}\n",
            texte(&self.inactif_apres_min, "10")
        ));
        s.push_str(&format!(
            "masquer_apres_min = {}\n",
            texte(&self.masquer_apres_min, "60")
        ));
        s.push_str(&format!("rotation_s = {}\n", texte(&self.rotation_s, "20")));
        if let Some(nom) = &self.personnage {
            s.push_str(&format!("personnage = {}\n", cle_toml(nom)));
        }
        s.push_str("\n[projets]\n");
        s.push_str(
            "# Refusé par défaut : seuls ces dossiers (chemins complets) affichent leur nom.\n",
        );
        if self.entrees.is_empty() {
            s.push_str("autorises = []\n");
        } else {
            s.push_str("autorises = [\n");
            for e in &self.entrees {
                s.push_str(&format!("  {},\n", cle_toml(&e.forme)));
            }
            s.push_str("]\n");
        }
        if self.entrees.iter().any(|e| e.alias.is_some()) {
            s.push_str("\n[projets.alias]\n");
            s.push_str("# Nom affiché sur Discord à la place du nom du dossier.\n");
            // Une clé répétée rendrait le fichier illisible : une seule ligne par forme.
            let mut ecrites: Vec<&str> = Vec::new();
            for e in &self.entrees {
                if let Some(alias) = &e.alias
                    && !ecrites.contains(&e.forme.as_str())
                {
                    ecrites.push(&e.forme);
                    s.push_str(&format!("{} = {}\n", cle_toml(&e.forme), cle_toml(alias)));
                }
            }
        }
        for (nom, pack) in &self.personnages {
            s.push_str(&format!("\n[personnages.{}]\n", cle_toml(nom)));
            if let Some(url) = &pack.defaut {
                s.push_str(&format!("defaut = {}\n", cle_toml(url)));
            }
            for humeur in Humeur::TOUTES {
                if let Some(url) = pack.humeurs.get(&humeur) {
                    s.push_str(&format!("{} = {}\n", humeur.cle(), cle_toml(url)));
                }
            }
        }
        s
    }

    /// Réécrit `cible` en entier : atomique, 0600, jamais à travers un lien.
    ///
    /// Le texte rendu est relu et validé avant d'écrire : s'il ne redonne pas la
    /// même liste blanche, les mêmes alias, le même personnage et les mêmes
    /// packs, rien n'est écrit.
    pub fn ecrire(&self, cible: &Path, home: Option<&OsStr>) -> Result<(), ErreurEdition> {
        if fs::symlink_metadata(cible).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(ErreurEdition::LienSymbolique);
        }
        let texte = self.rendre();
        if !self.relecture_fidele(&texte, home) {
            log::warn!("config rendue invalide, rien écrit");
            return Err(ErreurEdition::Ecriture);
        }
        let resultat = match cible.parent() {
            Some(parent) => fs::create_dir_all(parent),
            None => Ok(()),
        }
        .and_then(|_| ecrire_fichier_atomique(cible, texte.as_bytes(), 0o600));
        resultat.map_err(|e| {
            log::warn!("écriture de config.toml impossible : {:?}", e.kind());
            ErreurEdition::Ecriture
        })
    }
}

impl ConfigEditable {
    fn relecture_fidele(&self, texte: &str, home: Option<&OsStr>) -> bool {
        let Ok(table) = texte.parse::<toml::Table>() else {
            return false;
        };
        let Ok(Config {
            projets_autorises,
            alias,
            personnage,
            personnages,
            ..
        }) = valider(&table, home)
        else {
            return false;
        };
        let attendus: Vec<&PathBuf> = self.entrees.iter().map(|e| &e.resolu).collect();
        projets_autorises.iter().eq(attendus)
            && alias == self.alias_par_chemin()
            && personnage == self.personnage
            && personnages == self.personnages
    }
}

/// Alias issu d'une saisie : vide ou égal au nom du dossier, pas d'alias.
fn alias_saisi(saisi: &str, resolu: &Path) -> Result<Option<String>, ErreurEdition> {
    let nom = saisi.trim();
    if nom.is_empty() || nom == nom_dossier(resolu) {
        Ok(None)
    } else if alias_valide(nom) {
        Ok(Some(nom.to_string()))
    } else {
        Err(ErreurEdition::NomInvalide)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use tempfile::TempDir;

    fn dossier(home: &Path, nom: &str) -> PathBuf {
        let d = home.join(nom);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn lire_texte(home: &Path, texte: &str) -> Result<ConfigEditable, ErreurEdition> {
        let f = home.join("config.toml");
        fs::write(&f, texte).unwrap();
        ConfigEditable::lire(&f, Some(home.as_os_str()))
    }

    fn vide() -> ConfigEditable {
        ConfigEditable::lire(Path::new("/inexistant/config.toml"), None).unwrap()
    }

    fn avec(entrees: &[(&str, Option<&str>)]) -> ConfigEditable {
        let mut c = vide();
        c.client_id = Some(toml::Value::String("123".into()));
        c.entrees = entrees
            .iter()
            .map(|(forme, alias)| Entree {
                forme: forme.to_string(),
                resolu: PathBuf::from(forme),
                alias: alias.map(str::to_string),
            })
            .collect();
        c
    }

    #[test]
    fn rendre_format_exact() {
        let c = avec(&[
            ("~/W/AURA", None),
            ("~/W/discord-rich-claude", Some("DiscordRichClaude")),
        ]);
        let attendu = "\
# Configuration de discord-rich-claude.
# ID de l'application Discord : Developer Portal > General Information > Application ID.
client_id = \"123\"
inactif_apres_min = 10
masquer_apres_min = 60
rotation_s = 20

[projets]
# Refusé par défaut : seuls ces dossiers (chemins complets) affichent leur nom.
autorises = [
  \"~/W/AURA\",
  \"~/W/discord-rich-claude\",
]

[projets.alias]
# Nom affiché sur Discord à la place du nom du dossier.
\"~/W/discord-rich-claude\" = \"DiscordRichClaude\"
";
        assert_eq!(c.rendre(), attendu);
    }

    #[test]
    fn config_absente_rendue_sans_personnage() {
        assert_eq!(
            vide().rendre(),
            "# Configuration de discord-rich-claude.\n\
             # ID de l'application Discord : Developer Portal > General Information > Application ID.\n\
             client_id = \"\"\n\
             inactif_apres_min = 10\n\
             masquer_apres_min = 60\n\
             rotation_s = 20\n\
             \n\
             [projets]\n\
             # Refusé par défaut : seuls ces dossiers (chemins complets) affichent leur nom.\n\
             autorises = []\n"
        );
    }

    #[test]
    fn config_neuve_relue_rendue_a_l_octet_pres() {
        let tmp = TempDir::new().unwrap();
        let c = lire_texte(tmp.path(), crate::config::CONFIG_PAR_DEFAUT).unwrap();
        assert_eq!(c.rendre(), crate::config::CONFIG_PAR_DEFAUT);
    }

    #[test]
    fn rendre_sans_alias_omet_la_table() {
        let c = avec(&[("~/a", None)]);
        assert!(!c.rendre().contains("[projets.alias]"));
    }

    #[test]
    fn rendre_liste_vide() {
        let c = avec(&[]);
        assert!(c.rendre().contains("autorises = []\n"));
        assert!(!c.rendre().contains("[projets.alias]"));
    }

    #[test]
    fn lire_absent_valeurs_par_defaut() {
        let rendu = vide().rendre();
        for ligne in [
            "client_id = \"\"",
            "inactif_apres_min = 10",
            "masquer_apres_min = 60",
            "rotation_s = 20",
            "autorises = []",
        ] {
            assert!(rendu.contains(ligne), "{ligne} absent de :\n{rendu}");
        }
    }

    #[test]
    fn lire_garde_la_forme_ecrite() {
        let home = TempDir::new().unwrap();
        dossier(home.path(), "p");
        let c = lire_texte(
            home.path(),
            "client_id = 123\ninactif_apres_min = 10.5\n[projets]\nautorises = [\"~/p\"]\n",
        )
        .unwrap();
        let rendu = c.rendre();
        assert!(rendu.contains("client_id = 123\n"));
        assert!(rendu.contains("inactif_apres_min = 10.5\n"));
        assert!(rendu.contains("  \"~/p\",\n"));
        assert_eq!(c.affiches(None)[0].chemin, "~/p");
    }

    #[test]
    fn lire_config_invalide() {
        let home = TempDir::new().unwrap();
        for texte in [
            "ceci n'est pas du toml",
            "[projets]\nautorises = [\"relatif\"]\n",
        ] {
            assert_eq!(
                lire_texte(home.path(), texte).unwrap_err(),
                ErreurEdition::ConfigInvalide
            );
        }
    }

    #[test]
    fn lire_lien_symbolique() {
        let tmp = TempDir::new().unwrap();
        let vrai = tmp.path().join("vrai.toml");
        fs::write(&vrai, "").unwrap();
        let lien = tmp.path().join("config.toml");
        symlink(&vrai, &lien).unwrap();
        assert_eq!(
            ConfigEditable::lire(&lien, None).unwrap_err(),
            ErreurEdition::LienSymbolique
        );
    }

    #[test]
    fn forme_ecrite_tilde_sous_home() {
        let home = Path::new("/Users/x");
        let h = Some(home.as_os_str());
        assert_eq!(forme_ecrite(Path::new("/Users/x/W/X/"), h), "~/W/X");
        assert_eq!(forme_ecrite(Path::new("/Users/x"), h), "~");
        assert_eq!(forme_ecrite(Path::new("/opt/X"), h), "/opt/X");
        assert_eq!(forme_ecrite(Path::new("/Users/xy/Z"), h), "/Users/xy/Z");
        assert_eq!(forme_ecrite(Path::new("/"), h), "/");
    }

    #[test]
    fn ajouter_deja_present_compare_les_chemins_resolus() {
        let home = TempDir::new().unwrap();
        let reel = dossier(home.path(), "reel");
        let lien = home.path().join("lien");
        symlink(&reel, &lien).unwrap();
        let h = Some(home.path().as_os_str());
        let mut c = vide();
        c.ajouter(&reel, "", h).unwrap();
        assert!(c.contient(&lien, h));
        assert_eq!(c.ajouter(&lien, "", h), Err(ErreurEdition::DejaPresent));
        assert_eq!(c.affiches(None).len(), 1);
    }

    #[test]
    fn ajouter_nom_vide_ou_egal_au_dossier_sans_alias() {
        let home = TempDir::new().unwrap();
        let h = Some(home.path().as_os_str());
        let mut c = vide();
        c.ajouter(&dossier(home.path(), "a"), "  ", h).unwrap();
        c.ajouter(&dossier(home.path(), "b"), " b ", h).unwrap();
        assert!(!c.rendre().contains("[projets.alias]"));
    }

    #[test]
    fn renommer_pose_puis_retire_l_alias() {
        let mut c = avec(&[("/p/a", None)]);
        c.renommer("/p/a", " Beau ").unwrap();
        assert_eq!(c.nom_affiche("/p/a").as_deref(), Some("Beau"));
        assert!(c.rendre().contains("\"/p/a\" = \"Beau\""));
        c.renommer("/p/a", "a").unwrap();
        assert_eq!(c.nom_affiche("/p/a").as_deref(), Some("a"));
        assert!(!c.rendre().contains("[projets.alias]"));
    }

    #[test]
    fn renommer_33_caracteres_refuse_sans_changer() {
        let mut c = avec(&[("/p/a", Some("Avant"))]);
        let avant = c.rendre();
        assert_eq!(
            c.renommer("/p/a", &"x".repeat(33)),
            Err(ErreurEdition::NomInvalide)
        );
        assert_eq!(
            c.renommer("/p/a", "tab\tulation"),
            Err(ErreurEdition::NomInvalide)
        );
        assert_eq!(c.rendre(), avant);
    }

    #[test]
    fn changer_dossier_garde_l_alias() {
        let home = TempDir::new().unwrap();
        let h = Some(home.path().as_os_str());
        let mut c = vide();
        c.ajouter(&dossier(home.path(), "a"), "Zed", h).unwrap();
        c.changer_dossier("~/a", &dossier(home.path(), "b"), h)
            .unwrap();
        let rendu = c.rendre();
        assert!(rendu.contains("\"~/b\" = \"Zed\""));
        assert!(!rendu.contains("~/a"));
    }

    #[test]
    fn changer_dossier_vers_un_dossier_deja_present() {
        let home = TempDir::new().unwrap();
        let h = Some(home.path().as_os_str());
        let mut c = vide();
        c.ajouter(&dossier(home.path(), "a"), "", h).unwrap();
        c.ajouter(&dossier(home.path(), "b"), "", h).unwrap();
        let avant = c.rendre();
        assert_eq!(
            c.changer_dossier("~/a", &home.path().join("b"), h),
            Err(ErreurEdition::DejaPresent)
        );
        assert_eq!(c.rendre(), avant);
    }

    #[test]
    fn retirer_retire_aussi_l_alias() {
        let mut c = avec(&[("/p/a", Some("A2")), ("/p/b", None)]);
        c.retirer("/p/a").unwrap();
        let rendu = c.rendre();
        assert!(!rendu.contains("/p/a"));
        assert!(!rendu.contains("A2"));
        assert!(rendu.contains("/p/b"));
    }

    #[test]
    fn chemin_inconnu_projet_absent() {
        let home = TempDir::new().unwrap();
        let h = Some(home.path().as_os_str());
        let mut c = avec(&[("/p/a", None)]);
        assert_eq!(c.renommer("/x", "n"), Err(ErreurEdition::ProjetAbsent));
        assert_eq!(
            c.changer_dossier("/x", home.path(), h),
            Err(ErreurEdition::ProjetAbsent)
        );
        assert_eq!(c.retirer("/x"), Err(ErreurEdition::ProjetAbsent));
        assert_eq!(ErreurEdition::ProjetAbsent.message(), None);
    }

    #[test]
    fn affiches_tries_sans_casse_et_alias_prioritaire() {
        let home = TempDir::new().unwrap();
        let h = Some(home.path().as_os_str());
        let mut c = vide();
        c.ajouter(&dossier(home.path(), "b"), "", h).unwrap();
        c.ajouter(&dossier(home.path(), "A"), "", h).unwrap();
        c.ajouter(&dossier(home.path(), "c"), "Zed", h).unwrap();
        let noms: Vec<String> = c.affiches(None).into_iter().map(|p| p.nom).collect();
        assert_eq!(noms, ["A", "b", "Zed"]);
    }

    #[test]
    fn aller_retour_caracteres_speciaux() {
        let home = TempDir::new().unwrap();
        let h = Some(home.path().as_os_str());
        let dossier = dossier(home.path(), "Mon \"dossier\" l'été \\ 🦀 «x»");
        let alias = "Mon \"Projet\" l'a \\ é🦀 «x»";
        let mut c = vide();
        c.ajouter(&dossier, alias, h).unwrap();
        let cible = home.path().join("sortie.toml");
        c.ecrire(&cible, h).unwrap();

        let relu = ConfigEditable::lire(&cible, h).unwrap();
        assert_eq!(relu.affiches(None)[0].nom, alias);

        let texte = fs::read_to_string(&cible).unwrap();
        let config = valider(&texte.parse::<toml::Table>().unwrap(), h).unwrap();
        let resolu = resoudre(&dossier, false).unwrap();
        assert_eq!(
            config.projets_autorises.as_slice(),
            std::slice::from_ref(&resolu)
        );
        assert_eq!(config.alias.get(&resolu).map(String::as_str), Some(alias));

        let sous = dossier.join("src");
        fs::create_dir_all(&sous).unwrap();
        assert_eq!(
            crate::carte::nom_projet(sous.to_str(), &config.projets_autorises, &config.alias),
            alias
        );
    }

    #[test]
    fn doublon_dans_autorises_reste_lisible_apres_ajout() {
        let home = TempDir::new().unwrap();
        let h = Some(home.path().as_os_str());
        let p = dossier(home.path(), "p");
        let q = dossier(home.path(), "q");
        let abs = p.display();
        let mut c = lire_texte(
            home.path(),
            &format!(
                "[projets]\nautorises = [\"{abs}\", \"{abs}\"]\n[projets.alias]\n\"{abs}\" = \"Pp\"\n"
            ),
        )
        .unwrap();
        c.ajouter(&q, "", h).unwrap();
        let cible = home.path().join("sortie.toml");
        c.ecrire(&cible, h).unwrap();
        let texte = fs::read_to_string(&cible).unwrap();
        assert_eq!(texte.matches("Pp").count(), 1, "{texte}");
        let relu = ConfigEditable::lire(&cible, h).unwrap();
        assert_eq!(relu.affiches(None).len(), 3);
    }

    #[test]
    fn cle_avec_antislash_apostrophe_et_saut_de_ligne() {
        let home = TempDir::new().unwrap();
        let h = Some(home.path().as_os_str());
        let mut c = vide();
        c.ajouter(&dossier(home.path(), "a\\b'c"), "Zed", h)
            .unwrap();
        let table = c.rendre().parse::<toml::Table>().unwrap();
        let config = valider(&table, h).unwrap();
        assert_eq!(config.alias.values().collect::<Vec<_>>(), ["Zed"]);

        let mut c = avec(&[("/p/a\nb\tc\u{7f}", Some("N"))]);
        c.entrees[0].resolu = PathBuf::from("/p/a\nb\tc\u{7f}");
        let rendu = c.rendre();
        assert!(!rendu.contains("a\nb"), "{rendu}");
        let table = rendu.parse::<toml::Table>().unwrap();
        let config = valider(&table, None).unwrap();
        assert_eq!(config.alias.len(), 1);
    }

    #[test]
    fn cle_toml_echappe_tout() {
        assert_eq!(
            cle_toml("a\\b\"c'd\n\u{1}"),
            "\"a\\\\b\\\"c'd\\u000A\\u0001\""
        );
    }

    #[test]
    fn ecrire_refuse_une_config_rendue_invalide() {
        let tmp = TempDir::new().unwrap();
        let cible = tmp.path().join("config.toml");
        // Forme relative : la relecture la refuse.
        let c = avec(&[("relatif", None)]);
        assert_eq!(c.ecrire(&cible, None), Err(ErreurEdition::Ecriture));
        assert!(!cible.exists());
    }

    #[test]
    fn ecrire_refuse_si_la_relecture_differe() {
        let tmp = TempDir::new().unwrap();
        let cible = tmp.path().join("config.toml");
        let mut c = avec(&[("/p/a", None)]);
        c.entrees[0].resolu = PathBuf::from("/p/autre");
        assert_eq!(c.ecrire(&cible, None), Err(ErreurEdition::Ecriture));
        assert!(!cible.exists());
    }

    #[test]
    fn racine_et_dossier_personnel_refuses() {
        let home = TempDir::new().unwrap();
        let h = Some(home.path().as_os_str());
        let mut c = vide();
        assert_eq!(
            c.ajouter(Path::new("/"), "", h),
            Err(ErreurEdition::DossierTropLarge)
        );
        assert_eq!(
            c.ajouter(home.path(), "", h),
            Err(ErreurEdition::DossierTropLarge)
        );
        c.ajouter(&dossier(home.path(), "a"), "", h).unwrap();
        assert_eq!(
            c.changer_dossier("~/a", Path::new("/"), h),
            Err(ErreurEdition::DossierTropLarge)
        );
        assert_eq!(
            c.changer_dossier("~/a", home.path(), h),
            Err(ErreurEdition::DossierTropLarge)
        );
        assert_eq!(c.affiches(None).len(), 1);
        assert_eq!(
            ErreurEdition::DossierTropLarge.message(),
            Some("Choisis un dossier de projet, pas la racine ni le dossier personnel.")
        );
    }

    #[test]
    fn ecrire_cree_le_parent_en_0600() {
        let tmp = TempDir::new().unwrap();
        let cible = tmp.path().join("a/b/config.toml");
        avec(&[("/p/a", None)]).ecrire(&cible, None).unwrap();
        assert_eq!(
            fs::metadata(&cible).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(fs::read_to_string(&cible).unwrap().contains("/p/a"));
    }

    #[test]
    fn ecrire_resserre_un_fichier_plus_large() {
        let tmp = TempDir::new().unwrap();
        let cible = tmp.path().join("config.toml");
        fs::write(&cible, "ancien").unwrap();
        fs::set_permissions(&cible, fs::Permissions::from_mode(0o644)).unwrap();
        vide().ecrire(&cible, None).unwrap();
        assert_eq!(
            fs::metadata(&cible).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn ecrire_refuse_un_lien() {
        let tmp = TempDir::new().unwrap();
        let vrai = tmp.path().join("vrai.toml");
        fs::write(&vrai, "intact").unwrap();
        let lien = tmp.path().join("config.toml");
        symlink(&vrai, &lien).unwrap();
        assert_eq!(
            vide().ecrire(&lien, None),
            Err(ErreurEdition::LienSymbolique)
        );
        assert_eq!(fs::read_to_string(&vrai).unwrap(), "intact");
    }

    /// Deux packs, "Chara" (complet, actif) et "Sayori", écrits dans le désordre.
    const AVEC_PACKS: &str = r#"personnage = "Chara"

[projets]
autorises = ["~/a"]

[projets.alias]
"~/a" = "Aa"

[personnages.Sayori]
defaut = "https://exemple.org/s.gif"

[personnages.Chara]
dort = "https://exemple.org/c-dort.gif"
attend = "https://exemple.org/c-attend.gif"
pilote = "https://exemple.org/c-pilote.gif"
construit = "https://exemple.org/c-construit.gif"
reflechit = "https://exemple.org/c-reflechit.gif"
defaut = "https://exemple.org/c.gif"
"#;

    fn valide(texte: &str, home: Option<&OsStr>) -> Config {
        valider(&texte.parse::<toml::Table>().unwrap(), home).unwrap()
    }

    fn avec_packs(noms: &[&str]) -> ConfigEditable {
        let mut c = vide();
        for nom in noms {
            c.ajouter_personnage(nom, "https://exemple.org/x.gif")
                .unwrap();
        }
        c
    }

    #[test]
    fn rendu_sans_personnage_inchange() {
        let rendu = avec(&[("~/a", Some("Aa"))]).rendre();
        assert!(!rendu.contains("personnage"), "{rendu}");
        assert!(!rendu.contains("[personnages"), "{rendu}");
    }

    #[test]
    fn edition_de_projet_garde_les_packs() {
        let home = TempDir::new().unwrap();
        let h = Some(home.path().as_os_str());
        dossier(home.path(), "a");
        let avant = valide(AVEC_PACKS, h);
        let mut c = lire_texte(home.path(), AVEC_PACKS).unwrap();
        c.ajouter(&dossier(home.path(), "b"), "", h).unwrap();
        let cible = home.path().join("sortie.toml");
        c.ecrire(&cible, h).unwrap();
        let apres = valide(&fs::read_to_string(&cible).unwrap(), h);
        assert_eq!(apres.projets_autorises.len(), 2);
        assert_eq!(apres.personnage, avant.personnage);
        assert_eq!(apres.personnages, avant.personnages);
    }

    #[test]
    fn rendu_ordre_des_cles() {
        let home = TempDir::new().unwrap();
        dossier(home.path(), "a");
        let rendu = lire_texte(home.path(), AVEC_PACKS).unwrap().rendre();
        assert!(
            rendu.contains("rotation_s = 20\npersonnage = \"Chara\"\n\n[projets]\n"),
            "{rendu}"
        );
        let packs = "\"~/a\" = \"Aa\"

[personnages.\"Chara\"]
defaut = \"https://exemple.org/c.gif\"
reflechit = \"https://exemple.org/c-reflechit.gif\"
construit = \"https://exemple.org/c-construit.gif\"
pilote = \"https://exemple.org/c-pilote.gif\"
attend = \"https://exemple.org/c-attend.gif\"
dort = \"https://exemple.org/c-dort.gif\"

[personnages.\"Sayori\"]
defaut = \"https://exemple.org/s.gif\"
";
        assert!(rendu.ends_with(packs), "{rendu}");
    }

    #[test]
    fn aller_retour_nom_a_caracteres_speciaux() {
        let home = TempDir::new().unwrap();
        let h = Some(home.path().as_os_str());
        let nom = "Cha\"ra \\ é 🙂.x & y";
        let cible = home.path().join("sortie.toml");
        avec_packs(&[nom]).ecrire(&cible, h).unwrap();
        let relu = ConfigEditable::lire(&cible, h).unwrap();
        assert_eq!(relu.personnages(), [nom, "Runa"]);
        assert_eq!(relu.personnage_actif(), Some(nom));
    }

    #[test]
    fn relecture_refuse_un_pack_perdu() {
        let mut c = avec_packs(&["Chara", "Sayori"]);
        let rendu = c.rendre();
        assert!(c.relecture_fidele(&rendu, None));
        // Le pack actif est "Sayori" : sans ce bloc-ci la config reste valide.
        let sans_pack = rendu.replace(
            "\n[personnages.\"Chara\"]\ndefaut = \"https://exemple.org/x.gif\"\n",
            "",
        );
        assert_ne!(sans_pack, rendu);
        assert!(!c.relecture_fidele(&sans_pack, None));

        let sans_actif = rendu.replace("personnage = \"Sayori\"\n", "");
        assert_ne!(sans_actif, rendu);
        assert!(!c.relecture_fidele(&sans_actif, None));

        c.choisir_personnage(None).unwrap();
        assert!(!c.relecture_fidele(&rendu, None));
    }

    #[test]
    fn choisir_personnage_cas() {
        let mut c = avec_packs(&["Chara", "Sayori"]);
        assert_eq!(c.choisir_personnage(Some("Chara")), Ok(true));
        assert_eq!(c.personnage_actif(), Some("Chara"));
        assert_eq!(c.choisir_personnage(Some("Chara")), Ok(false));
        assert_eq!(
            c.choisir_personnage(Some("chara")),
            Err(ErreurEdition::PersonnageAbsent)
        );
        assert_eq!(c.personnage_actif(), Some("Chara"));
        assert_eq!(c.choisir_personnage(None), Ok(true));
        assert_eq!(c.personnage_actif(), None);
        assert_eq!(c.choisir_personnage(None), Ok(false));
    }

    #[test]
    fn ajouter_personnage_cas() {
        let mut c = vide();
        c.ajouter_personnage(" Chara ", " https://exemple.org/c.gif\n")
            .unwrap();
        assert_eq!(c.personnages(), ["Chara", "Runa"]);
        assert_eq!(c.personnage_actif(), Some("Chara"));
        assert_eq!(
            c.personnages["Chara"],
            Pack {
                defaut: Some("https://exemple.org/c.gif".into()),
                ..Pack::default()
            }
        );

        let avant = c.rendre();
        let adresse = "https://exemple.org/d.gif";
        assert_eq!(
            c.ajouter_personnage(" Chara", adresse),
            Err(ErreurEdition::PersonnageExistant)
        );
        for nom in [&"x".repeat(33), "  "] {
            assert_eq!(
                c.ajouter_personnage(nom, adresse),
                Err(ErreurEdition::NomInvalide)
            );
        }
        let longue = format!("https://exemple.org/{}", "a".repeat(237));
        assert_eq!(longue.len(), 257);
        for mauvaise in ["file:///x.gif", &longue] {
            assert_eq!(
                c.ajouter_personnage("Sayori", mauvaise),
                Err(ErreurEdition::AdresseInvalide)
            );
        }
        assert_eq!(c.rendre(), avant);
        assert_eq!(c.nom_personnage_libre(" Sayori ").as_deref(), Ok("Sayori"));
    }

    #[test]
    fn adresse_saisie_cas() {
        assert_eq!(
            adresse_saisie("  https://exemple.org/c.gif \n").as_deref(),
            Ok("https://exemple.org/c.gif")
        );
        let longue = format!("https://exemple.org/{}", "a".repeat(237));
        assert_eq!(longue.len(), 257);
        for mauvaise in ["file:///x.gif", &longue, "", "   "] {
            assert_eq!(
                adresse_saisie(mauvaise),
                Err(ErreurEdition::AdresseInvalide),
                "{mauvaise:?}"
            );
        }
    }

    #[test]
    fn reecriture_d_un_pack_sans_defaut_ni_actif() {
        let home = TempDir::new().unwrap();
        let h = Some(home.path().as_os_str());
        dossier(home.path(), "a");
        let cible = home.path().join("config.toml");
        let texte = "[personnages.Chara]
pilote = \"https://exemple.org/p.gif\"
dort = \"https://exemple.org/d.gif\"
";
        fs::write(&cible, texte).unwrap();
        let avant = valide(texte, h);
        let mut c = ConfigEditable::lire(&cible, h).unwrap();
        c.ajouter(&home.path().join("a"), "", h).unwrap();
        c.ecrire(&cible, h).unwrap();
        let apres = valide(&fs::read_to_string(&cible).unwrap(), h);
        assert_eq!(apres.projets_autorises.len(), 1);
        assert_eq!(apres.personnage, None);
        assert_eq!(apres.personnages, avant.personnages);
    }

    #[test]
    fn personnages_tries_sans_casse() {
        let c = avec_packs(&["zoe", "Abel", "bob"]);
        assert_eq!(c.personnages(), ["Abel", "bob", "Runa", "zoe"]);
        // La majuscule de "Zed" le mettrait avant "bob" dans un tri exact.
        let c = avec_packs(&["zoe", "Zed", "bob", "Bob", "Abel"]);
        assert_eq!(
            c.personnages(),
            ["Abel", "Bob", "bob", "Runa", "Zed", "zoe"]
        );
    }

    #[test]
    fn messages_des_erreurs_de_personnage() {
        assert_eq!(
            ErreurEdition::PersonnageExistant.message(),
            Some("Ce personnage existe déjà.")
        );
        assert_eq!(
            ErreurEdition::AdresseInvalide.message(),
            Some(
                "Adresse invalide : elle doit commencer par https:// et faire au plus 256 caractères."
            )
        );
        assert_eq!(ErreurEdition::PersonnageAbsent.message(), None);
    }

    fn pack_perso() -> Pack {
        Pack {
            defaut: Some("https://exemple.org/r.gif".into()),
            ..Pack::default()
        }
    }

    #[test]
    fn personnages_liste_toujours_le_pack_livre() {
        assert_eq!(vide().personnages(), ["Runa"]);
        assert_eq!(
            avec_packs(&["zoe", "Abel"]).personnages(),
            ["Abel", "Runa", "zoe"]
        );
        // Le pack du fichier porte le nom du modèle : une seule ligne.
        let mut c = vide();
        c.personnages.insert("Runa".into(), pack_perso());
        assert_eq!(c.personnages(), ["Runa"]);
        // Autre casse : un autre pack, après le modèle.
        let mut c = vide();
        c.personnages.insert("runa".into(), pack_perso());
        assert_eq!(c.personnages(), ["Runa", "runa"]);
    }

    #[test]
    fn choisir_le_pack_livre_absent_recopie_le_modele() {
        let mut c = vide();
        assert_eq!(c.choisir_personnage(Some("Runa")), Ok(true));
        assert_eq!(c.personnage_actif(), Some("Runa"));
        assert_eq!(c.personnages["Runa"], crate::config::pack_livre());
        // Config absente puis clic « Runa » : le texte de la config neuve.
        assert_eq!(c.rendre(), crate::config::CONFIG_PAR_DEFAUT);
        assert_eq!(c.choisir_personnage(Some("Runa")), Ok(false));
    }

    #[test]
    fn choisir_le_pack_livre_present_garde_celui_du_fichier() {
        let mut c = vide();
        c.personnages.insert("Runa".into(), pack_perso());
        assert_eq!(c.choisir_personnage(Some("Runa")), Ok(true));
        assert_eq!(c.personnages["Runa"], pack_perso());
        // « Aucun » retire la clé, le bloc reste.
        assert_eq!(c.choisir_personnage(None), Ok(true));
        assert_eq!(c.personnages["Runa"], pack_perso());
    }

    #[test]
    fn nom_du_pack_livre_jamais_libre() {
        let mut c = vide();
        assert_eq!(
            c.nom_personnage_libre(" Runa "),
            Err(ErreurEdition::PersonnageExistant)
        );
        assert_eq!(
            c.ajouter_personnage("Runa", "https://exemple.org/r.gif"),
            Err(ErreurEdition::PersonnageExistant)
        );
        assert_eq!(c.rendre(), vide().rendre());
        assert_eq!(c.nom_personnage_libre("runa"), Ok("runa".to_string()));
    }
}
