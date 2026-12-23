//! Enchaînement d'une édition depuis le menu (liste blanche, personnages) :
//! lecture, dialogues, opération sur une copie relue, écriture. Voir la spec,
//! 15.2 et 16.6.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::dialogues::{
    INVITE_AJOUT, INVITE_CHANGEMENT, Lanceur, QUESTION_ADRESSE, QUESTION_NOM_PERSONNAGE, alerter,
    choisir_dossier, confirmer_retrait, demander_nom, demander_texte,
};
use crate::projets::{ConfigEditable, ErreurEdition, adresse_saisie, nom_dossier};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Ajouter,
    /// Chemin tel qu'écrit dans `config.toml`.
    Renommer(String),
    ChangerDossier(String),
    Retirer(String),
    /// `None` : aucun personnage.
    ChoisirPersonnage(Option<String>),
    AjouterPersonnage,
}

/// Alerte d'une config invalide pour les actions de personnage.
pub const CONFIG_INVALIDE_PERSONNAGE: &str =
    "config.toml est invalide : corrige-la avant de changer de personnage.";

/// Ce que les dialogues ont décidé, à appliquer sur la config relue.
enum Decision<'a> {
    Ajouter(PathBuf, String),
    Renommer(&'a str, String),
    ChangerDossier(&'a str, PathBuf),
    Retirer(&'a str),
    ChoisirPersonnage(Option<&'a str>),
    AjouterPersonnage(String, String),
}

fn signaler(lancer: Lanceur, action: &Action, erreur: ErreurEdition) {
    let message = match (action, erreur) {
        (
            Action::ChoisirPersonnage(_) | Action::AjouterPersonnage,
            ErreurEdition::ConfigInvalide,
        ) => Some(CONFIG_INVALIDE_PERSONNAGE),
        _ => erreur.message(),
    };
    if let Some(message) = message {
        alerter(lancer, message);
    }
}

/// Dialogues, sur la première lecture. `None` : annulé, projet absent ou alerte déjà affichée.
/// Choisir un personnage n'ouvre aucun dialogue.
fn decider<'a>(
    action: &'a Action,
    config: &ConfigEditable,
    home: Option<&OsStr>,
    lancer: Lanceur,
) -> Option<Decision<'a>> {
    match action {
        Action::Ajouter => {
            let dossier = choisir_dossier(lancer, INVITE_AJOUT)?;
            if config.contient(&dossier, home) {
                signaler(lancer, action, ErreurEdition::DejaPresent);
                return None;
            }
            let saisi = demander_nom(lancer, &nom_dossier(&dossier))?;
            Some(Decision::Ajouter(dossier, saisi))
        }
        Action::Renommer(chemin) => {
            let nom = config.nom_affiche(chemin)?;
            let saisi = demander_nom(lancer, &nom)?;
            Some(Decision::Renommer(chemin, saisi))
        }
        Action::ChangerDossier(chemin) => {
            config.nom_affiche(chemin)?;
            let dossier = choisir_dossier(lancer, INVITE_CHANGEMENT)?;
            Some(Decision::ChangerDossier(chemin, dossier))
        }
        Action::Retirer(chemin) => {
            let nom = config.nom_affiche(chemin)?;
            confirmer_retrait(lancer, &nom).then_some(Decision::Retirer(chemin))
        }
        Action::ChoisirPersonnage(nom) => Some(Decision::ChoisirPersonnage(nom.as_deref())),
        Action::AjouterPersonnage => {
            let nom = demander_texte(lancer, QUESTION_NOM_PERSONNAGE, "")?;
            if let Err(e) = config.nom_personnage_libre(&nom) {
                signaler(lancer, action, e);
                return None;
            }
            let adresse = demander_texte(lancer, QUESTION_ADRESSE, "")?;
            let adresse = match adresse_saisie(&adresse) {
                Ok(a) => a,
                Err(e) => {
                    signaler(lancer, action, e);
                    return None;
                }
            };
            Some(Decision::AjouterPersonnage(nom, adresse))
        }
    }
}

/// Édite `config.toml`. `true` : `config.toml` a été écrit.
pub fn editer(action: &Action, config: &Path, home: Option<&OsStr>, lancer: Lanceur) -> bool {
    let premiere = match ConfigEditable::lire(config, home) {
        Ok(c) => c,
        Err(e) => {
            signaler(lancer, action, e);
            return false;
        }
    };
    let Some(decision) = decider(action, &premiere, home, lancer) else {
        return false;
    };
    // Les dialogues ont duré : on applique sur une copie fraîche.
    let resultat = ConfigEditable::lire(config, home).and_then(|mut c| {
        let journal = match decision {
            Decision::Ajouter(dossier, saisi) => c
                .ajouter(&dossier, &saisi, home)
                .map(|()| "projets modifiés depuis le menu"),
            Decision::Renommer(chemin, saisi) => c
                .renommer(chemin, &saisi)
                .map(|()| "projets modifiés depuis le menu"),
            Decision::ChangerDossier(chemin, dossier) => c
                .changer_dossier(chemin, &dossier, home)
                .map(|()| "projets modifiés depuis le menu"),
            Decision::Retirer(chemin) => c
                .retirer(chemin)
                .map(|()| "projets modifiés depuis le menu"),
            Decision::ChoisirPersonnage(nom) => {
                if !c.choisir_personnage(nom)? {
                    return Ok(None);
                }
                Ok("personnage changé depuis le menu")
            }
            Decision::AjouterPersonnage(nom, adresse) => c
                .ajouter_personnage(&nom, &adresse)
                .map(|()| "personnage ajouté depuis le menu"),
        }?;
        c.ecrire(config, home)?;
        Ok(Some(journal))
    });
    match resultat {
        Ok(Some(journal)) => {
            log::info!("{journal}");
            true
        }
        Ok(None) => false,
        Err(e) => {
            signaler(lancer, action, e);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialogues::Reponse;
    use std::collections::VecDeque;
    use std::fs;
    use std::io;
    use std::os::unix::fs::PermissionsExt;
    use tempfile::TempDir;

    fn ok(stdout: &str) -> Reponse {
        Reponse {
            code: 0,
            stdout: stdout.to_string(),
        }
    }

    fn annule() -> Reponse {
        Reponse {
            code: 1,
            stdout: String::new(),
        }
    }

    /// Joue `editer` avec des réponses scriptées ; `pendant` s'exécute à chaque appel.
    fn jouer(
        action: &Action,
        config: &Path,
        home: &Path,
        reponses: Vec<Reponse>,
        mut pendant: impl FnMut(usize),
    ) -> (bool, Vec<Vec<String>>) {
        let mut file: VecDeque<Reponse> = reponses.into();
        let mut appels: Vec<Vec<String>> = Vec::new();
        let ecrit = {
            let mut faux = |c: &[&str]| -> io::Result<Reponse> {
                appels.push(c.iter().map(|s| s.to_string()).collect());
                pendant(appels.len());
                Ok(file.pop_front().expect("appel imprévu au lanceur"))
            };
            editer(action, config, Some(home.as_os_str()), &mut faux)
        };
        (ecrit, appels)
    }

    fn cadre() -> (TempDir, PathBuf) {
        let tmp = TempDir::new().unwrap();
        let config = tmp.path().join("config.toml");
        (tmp, config)
    }

    fn lire(config: &Path, home: &Path) -> ConfigEditable {
        ConfigEditable::lire(config, Some(home.as_os_str())).unwrap()
    }

    fn dossier(home: &Path, nom: &str) -> PathBuf {
        let d = home.join(nom);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn avec_projet(config: &Path, home: &Path, nom: &str) {
        let d = dossier(home, nom);
        let mut c = ConfigEditable::lire(config, Some(home.as_os_str())).unwrap();
        c.ajouter(&d, "", Some(home.as_os_str())).unwrap();
        c.ecrire(config, Some(home.as_os_str())).unwrap();
    }

    #[test]
    fn ajouter_complet_ecrit_la_config() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        let p = dossier(home, "P");
        let (ecrit, appels) = jouer(
            &Action::Ajouter,
            &config,
            home,
            vec![ok(&format!("{}/\n", p.display())), ok("Joli\n")],
            |_| {},
        );
        assert!(ecrit);
        assert_eq!(appels.len(), 2);
        let c = lire(&config, home);
        assert_eq!(c.nom_affiche("~/P"), Some("Joli".to_string()));
    }

    #[test]
    fn nom_prerempli_vient_du_dossier() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        let p = dossier(home, "Mon Projet");
        let (_, appels) = jouer(
            &Action::Ajouter,
            &config,
            home,
            vec![ok(&format!("{}/\n", p.display())), annule()],
            |_| {},
        );
        assert_eq!(appels[1].last().unwrap(), "Mon Projet");
    }

    #[test]
    fn config_absente_ajout_cree_le_fichier() {
        let tmp = TempDir::new().unwrap();
        let home = tmp.path();
        let config = home.join("x/y/config.toml");
        let p = dossier(home, "P");
        let (ecrit, _) = jouer(
            &Action::Ajouter,
            &config,
            home,
            vec![ok(&format!("{}/\n", p.display())), ok("\n")],
            |_| {},
        );
        assert!(ecrit);
        let mode = fs::metadata(&config).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn annuler_le_dossier_ne_change_rien() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_projet(&config, home, "A");
        let avant = fs::read(&config).unwrap();
        let (ecrit, appels) = jouer(&Action::Ajouter, &config, home, vec![annule()], |_| {});
        assert!(!ecrit);
        assert_eq!(appels.len(), 1);
        assert_eq!(fs::read(&config).unwrap(), avant);
    }

    #[test]
    fn ajouter_deja_present_alerte_sans_demander_le_nom() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_projet(&config, home, "A");
        let a = home.join("A");
        let avant = fs::read(&config).unwrap();
        let (ecrit, appels) = jouer(
            &Action::Ajouter,
            &config,
            home,
            vec![ok(&format!("{}/\n", a.display())), ok("")],
            |_| {},
        );
        assert!(!ecrit);
        assert_eq!(appels.len(), 2);
        assert_eq!(
            appels[1].last().unwrap(),
            "Ce dossier est déjà dans la liste."
        );
        assert_eq!(fs::read(&config).unwrap(), avant);
    }

    #[test]
    fn config_invalide_alerte_sans_ecrire() {
        let (tmp, config) = cadre();
        fs::write(&config, "ceci n'est pas = = du toml").unwrap();
        let avant = fs::read(&config).unwrap();
        let (ecrit, appels) = jouer(&Action::Ajouter, &config, tmp.path(), vec![ok("")], |_| {});
        assert!(!ecrit);
        assert_eq!(appels.len(), 1);
        assert_eq!(
            appels[0].last().unwrap(),
            ErreurEdition::ConfigInvalide.message().unwrap()
        );
        assert_eq!(fs::read(&config).unwrap(), avant);
    }

    #[test]
    fn renommer_nom_invalide_alerte() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_projet(&config, home, "A");
        let avant = fs::read(&config).unwrap();
        let trop_long = "x".repeat(33);
        let (ecrit, appels) = jouer(
            &Action::Renommer("~/A".into()),
            &config,
            home,
            vec![ok(&format!("{trop_long}\n")), ok("")],
            |_| {},
        );
        assert!(!ecrit);
        assert_eq!(appels.len(), 2);
        assert_eq!(
            appels[1].last().unwrap(),
            ErreurEdition::NomInvalide.message().unwrap()
        );
        assert_eq!(fs::read(&config).unwrap(), avant);
    }

    #[test]
    fn renommer_prerempli_avec_le_nom_affiche_puis_ecrit() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_projet(&config, home, "A");
        let (ecrit, appels) = jouer(
            &Action::Renommer("~/A".into()),
            &config,
            home,
            vec![ok("Beau\n")],
            |_| {},
        );
        assert!(ecrit);
        assert_eq!(appels[0].last().unwrap(), "A");
        assert_eq!(lire(&config, home).nom_affiche("~/A"), Some("Beau".into()));
    }

    #[test]
    fn changer_dossier_garde_l_alias() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_projet(&config, home, "A");
        let b = dossier(home, "B");
        let mut c = lire(&config, home);
        c.renommer("~/A", "Joli").unwrap();
        c.ecrire(&config, Some(home.as_os_str())).unwrap();
        let (ecrit, _) = jouer(
            &Action::ChangerDossier("~/A".into()),
            &config,
            home,
            vec![ok(&format!("{}/\n", b.display()))],
            |_| {},
        );
        assert!(ecrit);
        let c = lire(&config, home);
        assert_eq!(c.nom_affiche("~/B"), Some("Joli".into()));
        assert_eq!(c.nom_affiche("~/A"), None);
    }

    #[test]
    fn changer_dossier_vers_lui_meme_alerte() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_projet(&config, home, "A");
        let a = home.join("A");
        let (ecrit, appels) = jouer(
            &Action::ChangerDossier("~/A".into()),
            &config,
            home,
            vec![ok(&format!("{}/\n", a.display())), ok("")],
            |_| {},
        );
        assert!(!ecrit);
        assert_eq!(
            appels[1].last().unwrap(),
            "Ce dossier est déjà dans la liste."
        );
    }

    #[test]
    fn retirer_confirme() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_projet(&config, home, "A");
        let (ecrit, appels) = jouer(
            &Action::Retirer("~/A".into()),
            &config,
            home,
            vec![ok("")],
            |_| {},
        );
        assert!(ecrit);
        assert_eq!(
            appels[0].last().unwrap(),
            "Retirer « A » des projets affichés ?"
        );
        assert_eq!(lire(&config, home).nom_affiche("~/A"), None);
    }

    #[test]
    fn retirer_annule() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_projet(&config, home, "A");
        let avant = fs::read(&config).unwrap();
        let (ecrit, _) = jouer(
            &Action::Retirer("~/A".into()),
            &config,
            home,
            vec![annule()],
            |_| {},
        );
        assert!(!ecrit);
        assert_eq!(fs::read(&config).unwrap(), avant);
    }

    #[test]
    fn projet_disparu_ne_fait_rien() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_projet(&config, home, "A");
        let avant = fs::read(&config).unwrap();
        for action in [
            Action::Renommer("~/absent".into()),
            Action::ChangerDossier("~/absent".into()),
            Action::Retirer("~/absent".into()),
        ] {
            let (ecrit, appels) = jouer(&action, &config, home, vec![], |_| {});
            assert!(!ecrit);
            assert!(appels.is_empty());
        }
        assert_eq!(fs::read(&config).unwrap(), avant);
    }

    #[test]
    fn projet_disparu_pendant_le_dialogue_sans_alerte() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_projet(&config, home, "A");
        let config2 = config.clone();
        let (ecrit, appels) = jouer(
            &Action::Renommer("~/A".into()),
            &config,
            home,
            vec![ok("Joli\n")],
            |_| fs::write(&config2, "[projets]\nautorises = []\n").unwrap(),
        );
        assert!(!ecrit);
        assert_eq!(appels.len(), 1);
    }

    #[test]
    fn modification_concurrente_gardee() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_projet(&config, home, "A");
        let b = dossier(home, "B");
        let p = dossier(home, "P");
        let config2 = config.clone();
        let home2 = home.to_path_buf();
        let (ecrit, _) = jouer(
            &Action::Ajouter,
            &config,
            home,
            vec![ok(&format!("{}/\n", p.display())), ok("Joli\n")],
            |n| {
                if n == 2 {
                    let mut c = ConfigEditable::lire(&config2, Some(home2.as_os_str())).unwrap();
                    c.ajouter(&b, "", Some(home2.as_os_str())).unwrap();
                    c.ecrire(&config2, Some(home2.as_os_str())).unwrap();
                }
            },
        );
        assert!(ecrit);
        let c = lire(&config, home);
        assert!(c.nom_affiche("~/A").is_some());
        assert!(c.nom_affiche("~/B").is_some());
        assert_eq!(c.nom_affiche("~/P"), Some("Joli".into()));
    }

    const URL_S: &str = "https://exemple.org/s.gif";
    const URL_C: &str = "https://exemple.org/c.gif";

    /// Config écrite à la main : son commentaire disparaît à la moindre réécriture.
    fn avec_packs(config: &Path, actif: &str) -> Vec<u8> {
        let texte = format!(
            "# à la main\npersonnage = \"{actif}\"\n\n[personnages.Natsuki]\ndefaut = \"{URL_C}\"\n\n[personnages.Sayori]\ndefaut = \"{URL_S}\"\n"
        );
        fs::write(config, &texte).unwrap();
        texte.into_bytes()
    }

    fn packs(config: &Path) -> toml::Value {
        let table: toml::Table = fs::read_to_string(config).unwrap().parse().unwrap();
        table["personnages"].clone()
    }

    #[test]
    fn choisir_personnage_ecrit_sans_dialogue() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_packs(&config, "Natsuki");
        let avant = packs(&config);
        let action = Action::ChoisirPersonnage(Some("Sayori".into()));
        let (ecrit, appels) = jouer(&action, &config, home, vec![], |_| {});
        assert!(ecrit);
        assert!(appels.is_empty());
        assert_eq!(lire(&config, home).personnage_actif(), Some("Sayori"));
        assert_eq!(packs(&config), avant);
    }

    #[test]
    fn choisir_aucun_retire_la_cle() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_packs(&config, "Sayori");
        let action = Action::ChoisirPersonnage(None);
        let (ecrit, appels) = jouer(&action, &config, home, vec![], |_| {});
        assert!(ecrit);
        assert!(appels.is_empty());
        assert!(
            !fs::read_to_string(&config)
                .unwrap()
                .contains("personnage =")
        );
    }

    #[test]
    fn choisir_le_personnage_deja_actif_n_ecrit_rien() {
        let (tmp, config) = cadre();
        let avant = avec_packs(&config, "Sayori");
        let action = Action::ChoisirPersonnage(Some("Sayori".into()));
        let (ecrit, appels) = jouer(&action, &config, tmp.path(), vec![], |_| {});
        assert!(!ecrit);
        assert!(appels.is_empty());
        assert_eq!(fs::read(&config).unwrap(), avant);
    }

    #[test]
    fn choisir_personnage_disparu_ne_fait_rien() {
        let (tmp, config) = cadre();
        let avant = avec_packs(&config, "Sayori");
        let action = Action::ChoisirPersonnage(Some("Yuri".into()));
        let (ecrit, appels) = jouer(&action, &config, tmp.path(), vec![], |_| {});
        assert!(!ecrit);
        assert!(appels.is_empty());
        assert_eq!(fs::read(&config).unwrap(), avant);
    }

    #[test]
    fn ajouter_personnage_ecrit_le_pack_et_l_active() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        let (ecrit, appels) = jouer(
            &Action::AjouterPersonnage,
            &config,
            home,
            vec![ok("Chara\n"), ok(&format!("  {URL_C} \n"))],
            |_| {},
        );
        assert!(ecrit);
        assert_eq!(appels.len(), 2);
        assert_eq!(
            appels[0][appels[0].len() - 2..],
            ["Nom du personnage :", ""]
        );
        assert_eq!(
            appels[1][appels[1].len() - 2..],
            ["Adresse de l'image (https://…) :", ""]
        );
        assert_eq!(lire(&config, home).personnage_actif(), Some("Chara"));
        let attendu: toml::Table = format!("[Chara]\ndefaut = \"{URL_C}\"\n").parse().unwrap();
        assert_eq!(packs(&config), toml::Value::Table(attendu));
    }

    #[test]
    fn ajouter_personnage_annule_a_chaque_etape() {
        let (tmp, config) = cadre();
        let avant = avec_packs(&config, "Sayori");
        for reponses in [vec![annule()], vec![ok("Chara\n"), annule()]] {
            let attendus = reponses.len();
            let (ecrit, appels) = jouer(
                &Action::AjouterPersonnage,
                &config,
                tmp.path(),
                reponses,
                |_| {},
            );
            assert!(!ecrit);
            assert_eq!(appels.len(), attendus);
            assert_eq!(fs::read(&config).unwrap(), avant);
        }
    }

    #[test]
    fn ajouter_personnage_nom_pris_alerte_avant_l_adresse() {
        let (tmp, config) = cadre();
        let avant = avec_packs(&config, "Sayori");
        let (ecrit, appels) = jouer(
            &Action::AjouterPersonnage,
            &config,
            tmp.path(),
            vec![ok("Sayori\n"), ok("")],
            |_| {},
        );
        assert!(!ecrit);
        assert_eq!(appels.len(), 2);
        assert_eq!(appels[1].last().unwrap(), "Ce personnage existe déjà.");
        assert_eq!(fs::read(&config).unwrap(), avant);
    }

    #[test]
    fn ajouter_personnage_adresse_invalide_alerte() {
        let (tmp, config) = cadre();
        let avant = avec_packs(&config, "Sayori");
        let (ecrit, appels) = jouer(
            &Action::AjouterPersonnage,
            &config,
            tmp.path(),
            vec![ok("Chara\n"), ok("file:///x.gif\n"), ok("")],
            |_| {},
        );
        assert!(!ecrit);
        assert_eq!(appels.len(), 3);
        assert_eq!(
            appels[2].last().unwrap(),
            "Adresse invalide : elle doit commencer par https:// et faire au plus 256 caractères."
        );
        assert_eq!(fs::read(&config).unwrap(), avant);
    }

    #[test]
    fn config_invalide_alerte_propre_au_personnage() {
        let (tmp, config) = cadre();
        fs::write(&config, "ceci n'est pas = = du toml").unwrap();
        let avant = fs::read(&config).unwrap();
        for (action, message) in [
            (
                Action::ChoisirPersonnage(Some("X".into())),
                "config.toml est invalide : corrige-la avant de changer de personnage.",
            ),
            (
                Action::AjouterPersonnage,
                "config.toml est invalide : corrige-la avant de changer de personnage.",
            ),
            (
                Action::Ajouter,
                "config.toml est invalide : corrige-la avant de modifier les projets.",
            ),
        ] {
            let (ecrit, appels) = jouer(&action, &config, tmp.path(), vec![ok("")], |_| {});
            assert!(!ecrit);
            assert_eq!(appels.len(), 1);
            assert_eq!(appels[0].last().unwrap(), message, "{action:?}");
        }
        assert_eq!(fs::read(&config).unwrap(), avant);
    }

    #[test]
    fn lien_symbolique_alerte_sans_ecrire_pour_un_personnage() {
        let (tmp, config) = cadre();
        let cible = tmp.path().join("cible.toml");
        let avant = avec_packs(&cible, "Sayori");
        std::os::unix::fs::symlink(&cible, &config).unwrap();
        let action = Action::ChoisirPersonnage(Some("Natsuki".into()));
        let (ecrit, appels) = jouer(&action, &config, tmp.path(), vec![ok("")], |_| {});
        assert!(!ecrit);
        assert_eq!(appels.len(), 1);
        assert_eq!(
            appels[0].last().unwrap(),
            "config.toml est un lien symbolique : modifie-la à la main."
        );
        assert_eq!(fs::read(&cible).unwrap(), avant);
    }

    #[test]
    fn ajout_garde_une_modification_concurrente() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_projet(&config, home, "A");
        let b = dossier(home, "B");
        let config2 = config.clone();
        let home2 = home.to_path_buf();
        let (ecrit, _) = jouer(
            &Action::AjouterPersonnage,
            &config,
            home,
            vec![ok("Chara\n"), ok(&format!("{URL_C}\n"))],
            |n| {
                if n == 2 {
                    let mut c = ConfigEditable::lire(&config2, Some(home2.as_os_str())).unwrap();
                    c.ajouter(&b, "", Some(home2.as_os_str())).unwrap();
                    c.ecrire(&config2, Some(home2.as_os_str())).unwrap();
                }
            },
        );
        assert!(ecrit);
        let c = lire(&config, home);
        assert!(c.nom_affiche("~/A").is_some());
        assert!(c.nom_affiche("~/B").is_some());
        assert_eq!(c.personnages(), ["Chara", "Runa"]);
    }

    #[test]
    fn choisir_le_pack_livre_absent_ecrit_le_modele() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        avec_packs(&config, "Natsuki");
        let avant = packs(&config);
        let action = Action::ChoisirPersonnage(Some("Runa".into()));
        let (ecrit, appels) = jouer(&action, &config, home, vec![], |_| {});
        assert!(ecrit);
        assert!(appels.is_empty());
        assert_eq!(lire(&config, home).personnage_actif(), Some("Runa"));
        let texte = fs::read_to_string(&config).unwrap();
        for h in crate::sessions::Humeur::TOUTES {
            let url = crate::config::pack_livre().image(h).unwrap().to_string();
            assert!(
                texte.contains(&format!("{} = \"{url}\"\n", h.cle())),
                "{texte}"
            );
        }
        let apres = packs(&config);
        assert_eq!(apres["Natsuki"], avant["Natsuki"]);
        assert_eq!(apres["Sayori"], avant["Sayori"]);
    }

    #[test]
    fn choisir_le_pack_livre_du_fichier_ne_le_remplace_pas() {
        let (tmp, config) = cadre();
        let home = tmp.path();
        fs::write(
            &config,
            format!("[personnages.Runa]\ndefaut = \"{URL_S}\"\n"),
        )
        .unwrap();
        let avant = packs(&config);
        let action = Action::ChoisirPersonnage(Some("Runa".into()));
        let (ecrit, appels) = jouer(&action, &config, home, vec![], |_| {});
        assert!(ecrit);
        assert!(appels.is_empty());
        assert_eq!(lire(&config, home).personnage_actif(), Some("Runa"));
        assert_eq!(packs(&config), avant);
    }

    #[test]
    fn cle_du_pack_livre_sans_bloc_reste_invalide() {
        let (tmp, config) = cadre();
        fs::write(&config, "personnage = \"Runa\"\n").unwrap();
        let action = Action::ChoisirPersonnage(Some("Runa".into()));
        let (ecrit, appels) = jouer(&action, &config, tmp.path(), vec![ok("")], |_| {});
        assert!(!ecrit);
        assert_eq!(appels.len(), 1);
        assert_eq!(
            appels[0].last().unwrap(),
            "config.toml est invalide : corrige-la avant de changer de personnage."
        );
        assert_eq!(
            fs::read_to_string(&config).unwrap(),
            "personnage = \"Runa\"\n"
        );
    }

    #[test]
    fn ajouter_personnage_nomme_comme_le_pack_livre_alerte() {
        let (tmp, config) = cadre();
        let avant = avec_packs(&config, "Sayori");
        let (ecrit, appels) = jouer(
            &Action::AjouterPersonnage,
            &config,
            tmp.path(),
            vec![ok("Runa\n"), ok("")],
            |_| {},
        );
        assert!(!ecrit);
        assert_eq!(appels.len(), 2);
        assert_eq!(appels[1].last().unwrap(), "Ce personnage existe déjà.");
        assert_eq!(fs::read(&config).unwrap(), avant);
    }
}
