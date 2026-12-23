//! Lecture de config.toml. Voir la spec, section 7.1.
//!
//! Tout défaut de config retombe sur `Config::default()` : aucun projet
//! autorisé, pas de `client_id`, donc rien de montré (refus par défaut).

use std::collections::BTreeMap;
use std::ffi::{CStr, CString, OsStr, OsString};
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::chemins::resoudre;
use crate::sessions::Humeur;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub client_id: Option<String>,
    pub inactif_apres_min: f64,
    pub masquer_apres_min: f64,
    pub rotation_s: f64,
    pub projets_autorises: Vec<PathBuf>,
    /// Alias d'affichage : clé = chemin autorisé résolu.
    pub alias: BTreeMap<PathBuf, String>,
    /// Nom du pack actif, toujours une clé de `personnages` (spec 16.4).
    pub personnage: Option<String>,
    pub personnages: BTreeMap<String, Pack>,
}

/// Images d'un personnage, une URL par humeur.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pack {
    pub defaut: Option<String>,
    pub humeurs: BTreeMap<Humeur, String>,
}

impl Pack {
    pub fn image(&self, humeur: Humeur) -> Option<&str> {
        self.humeurs
            .get(&humeur)
            .or(self.defaut.as_ref())
            .map(String::as_str)
    }
}

/// Nom du pack livré avec l'app (spec 18.3).
pub const NOM_PACK_LIVRE: &str = "Runa";

/// Dossier des images du pack livré, à un tag : jamais une branche.
const BASE_PACK_LIVRE: &str =
    "https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/";

/// Modèle du pack livré. Il ne sert qu'à écrire dans `config.toml`, jamais à
/// bâtir la carte (spec 18.3).
pub fn pack_livre() -> Pack {
    Pack {
        defaut: None,
        humeurs: Humeur::TOUTES
            .into_iter()
            .map(|h| (h, format!("{BASE_PACK_LIVRE}{}.gif", h.cle())))
            .collect(),
    }
}

impl Config {
    /// Image du pack actif pour `humeur`, `None` sans personnage.
    pub fn image_personnage(&self, humeur: Humeur) -> Option<&str> {
        self.personnages
            .get(self.personnage.as_ref()?)?
            .image(humeur)
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            client_id: None,
            inactif_apres_min: 10.0,
            masquer_apres_min: 60.0,
            rotation_s: 20.0,
            projets_autorises: Vec::new(),
            alias: BTreeMap::new(),
            personnage: None,
            personnages: BTreeMap::new(),
        }
    }
}

pub fn charger(chemin: &Path) -> Config {
    let octets = match std::fs::read(chemin) {
        Ok(o) => o,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            log::warn!("config absente : {}", chemin.display());
            return Config::default();
        }
        Err(e) => {
            log::warn!("config illisible, rien ne sera affiché : {:?}", e.kind());
            return Config::default();
        }
    };
    let texte = match String::from_utf8(octets) {
        Ok(t) => t,
        Err(_) => {
            log::warn!("config illisible, rien ne sera affiché : encodage invalide");
            return Config::default();
        }
    };
    let brut = match texte.parse::<toml::Table>() {
        Ok(t) => t,
        Err(e) => {
            log::warn!(
                "config illisible, rien ne sera affiché : {}",
                description_toml_invalide(&texte, &e)
            );
            return Config::default();
        }
    };
    let home = std::env::var_os("HOME");
    match valider(&brut, home.as_deref()) {
        Ok(c) => c,
        Err(message) => {
            log::warn!("config invalide, rien ne sera affiché : {message}");
            Config::default()
        }
    }
}

/// Texte de journal pour un TOML illisible : jamais le message du parseur, qui
/// peut citer le contenu (un chemin, un alias) ; seulement la ligne.
fn description_toml_invalide(texte: &str, e: &toml::de::Error) -> String {
    match e.span() {
        Some(span) => {
            let debut = span.start.min(texte.len());
            let ligne = texte.as_bytes()[..debut]
                .iter()
                .filter(|&&o| o == b'\n')
                .count()
                + 1;
            format!("TOML invalide (ligne {ligne})")
        }
        None => "TOML invalide".to_string(),
    }
}

/// Nom d'un projet : son alias, sinon le dernier élément du chemin résolu.
/// Sans entrée-sortie : `resolu` l'est déjà.
pub fn nom_affiche(resolu: &Path, alias: &BTreeMap<PathBuf, String>) -> String {
    alias.get(resolu).cloned().unwrap_or_else(|| {
        resolu
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

pub(crate) fn valider(brut: &toml::Table, home: Option<&OsStr>) -> Result<Config, String> {
    let client_id = match brut.get("client_id") {
        None => None,
        Some(toml::Value::String(s)) if s.is_empty() => None,
        Some(toml::Value::String(s)) => Some(s.clone()),
        Some(toml::Value::Integer(n)) => Some(n.to_string()),
        Some(_) => return Err("client_id doit être un texte".to_string()),
    };
    let autorises: Vec<&str> = match brut.get("projets") {
        None => Vec::new(),
        Some(toml::Value::Table(projets)) => match projets.get("autorises") {
            None => Vec::new(),
            Some(toml::Value::Array(liste)) => liste
                .iter()
                .map(toml::Value::as_str)
                .collect::<Option<Vec<&str>>>()
                .ok_or("projets.autorises doit être une liste de chemins")?,
            Some(_) => return Err("projets.autorises doit être une liste de chemins".to_string()),
        },
        Some(_) => return Err("[projets] doit être une table".to_string()),
    };
    let mut chemins = Vec::new();
    for p in autorises {
        chemins.push(resoudre_entree(p, home)?);
    }
    let mut alias = BTreeMap::new();
    if let Some(toml::Value::Table(projets)) = brut.get("projets") {
        match projets.get("alias") {
            None => {}
            Some(toml::Value::Table(table)) => {
                for (cle, valeur) in table {
                    let resolu = resoudre_entree(cle, home)
                        .map_err(|_| "alias pour un chemin non autorisé".to_string())?;
                    if !chemins.contains(&resolu) {
                        return Err("alias pour un chemin non autorisé".to_string());
                    }
                    match valeur {
                        toml::Value::String(a) if alias_valide(a) => {
                            alias.insert(resolu, a.clone());
                        }
                        _ => return Err("alias invalide".to_string()),
                    }
                }
            }
            Some(_) => return Err("projets.alias doit être une table".to_string()),
        }
    }
    let personnages = valider_personnages(brut.get("personnages"))?;
    let personnage = match brut.get("personnage") {
        None => None,
        Some(toml::Value::String(s)) if s.is_empty() => None,
        Some(toml::Value::String(s)) if personnages.contains_key(s) => Some(s.clone()),
        Some(toml::Value::String(_)) => return Err("personnage inconnu".to_string()),
        Some(_) => return Err("personnage doit être un texte".to_string()),
    };
    Ok(Config {
        client_id,
        inactif_apres_min: borne(
            brut.get("inactif_apres_min"),
            10.0,
            "inactif_apres_min",
            1.0,
            1440.0,
        )?,
        masquer_apres_min: borne(
            brut.get("masquer_apres_min"),
            60.0,
            "masquer_apres_min",
            1.0,
            1440.0,
        )?,
        rotation_s: borne(brut.get("rotation_s"), 20.0, "rotation_s", 5.0, 3600.0)?,
        projets_autorises: chemins,
        alias,
        personnage,
        personnages,
    })
}

/// Longueur maximale d'une URL d'image, en caractères.
pub const URL_MAX: usize = 256;

/// `https://` suivi d'une lettre ou d'un chiffre, sans `@` avant le premier
/// `/`, `?` ou `#` (pas d'identifiant dans une adresse publique), au plus
/// `URL_MAX` caractères, ASCII imprimable sans espace : rien d'autre ne part à
/// Discord.
pub fn url_valide(url: &str) -> bool {
    url.strip_prefix("https://").is_some_and(|reste| {
        let autorite = reste.split(['/', '?', '#']).next().unwrap_or_default();
        reste.starts_with(|c: char| c.is_ascii_alphanumeric()) && !autorite.contains('@')
    }) && url.chars().count() <= URL_MAX
        && url.chars().all(|c| ('!'..='~').contains(&c))
}

/// Tous les packs sont validés, même inactifs. Les messages ne citent ni nom
/// ni URL : ils vont au journal.
fn valider_personnages(valeur: Option<&toml::Value>) -> Result<BTreeMap<String, Pack>, String> {
    let table = match valeur {
        None => return Ok(BTreeMap::new()),
        Some(toml::Value::Table(t)) => t,
        Some(_) => return Err("[personnages] doit être une table".to_string()),
    };
    let pack_invalide = || "pack de personnage invalide".to_string();
    let mut packs = BTreeMap::new();
    for (nom, valeur) in table {
        let cles = valeur
            .as_table()
            .filter(|cles| alias_valide(nom) && !cles.is_empty())
            .ok_or_else(pack_invalide)?;
        let mut pack = Pack::default();
        for (cle, valeur) in cles {
            let humeur = Humeur::TOUTES.into_iter().find(|h| h.cle() == cle);
            if humeur.is_none() && cle != "defaut" {
                return Err(pack_invalide());
            }
            let url = valeur
                .as_str()
                .filter(|u| url_valide(u))
                .ok_or("URL de personnage invalide")?
                .to_string();
            match humeur {
                Some(h) => {
                    pack.humeurs.insert(h, url);
                }
                None => pack.defaut = Some(url),
            }
        }
        packs.insert(nom.clone(), pack);
    }
    Ok(packs)
}

/// Longueur maximale d'un alias, en caractères.
pub const ALIAS_MAX: usize = 32;

/// Un alias est non vide, sans espace en bordure, d'au plus `ALIAS_MAX`
/// caractères, sans caractère de contrôle.
pub fn alias_valide(alias: &str) -> bool {
    !alias.is_empty()
        && alias.trim() == alias
        && alias.chars().count() <= ALIAS_MAX
        && !alias.chars().any(char::is_control)
}

/// Tilde développé, chemin relatif refusé, chemin résolu (`resoudre(_, false)`).
pub fn resoudre_entree(p: &str, home: Option<&OsStr>) -> Result<PathBuf, String> {
    let developpe =
        developper_tilde(p, home).ok_or_else(|| format!("chemin invalide refusé : {p}"))?;
    if !developpe.is_absolute() {
        return Err(format!("chemin relatif refusé : {p}"));
    }
    resoudre(&developpe, false).map_err(|_| format!("chemin invalide refusé : {p}"))
}

/// Équivalent de `Path(p).expanduser()` : `~` et `~/…` passent par `HOME` (ou,
/// à défaut, par la base des utilisateurs), `~nom` par `getpwnam`. `None` si le
/// dossier personnel est introuvable (le `RuntimeError` de Python).
fn developper_tilde(p: &str, home: Option<&OsStr>) -> Option<PathBuf> {
    if !p.starts_with('~') {
        return Some(PathBuf::from(p));
    }
    let (premier, reste) = match p.find('/') {
        Some(i) => (&p[..i], &p[i..]),
        None => (p, ""),
    };
    let nom = &premier[1..];
    let dossier: OsString = if nom.is_empty() {
        match home {
            Some(h) => h.to_os_string(),
            None => dossier_utilisateur(None)?,
        }
    } else {
        dossier_utilisateur(Some(nom))?
    };
    // Comme `posixpath.expanduser` : les `/` finaux du dossier sont retirés.
    let mut octets = dossier.into_vec();
    while octets.last() == Some(&b'/') {
        octets.pop();
    }
    octets.extend_from_slice(reste.as_bytes());
    if octets.is_empty() {
        octets.push(b'/');
    }
    Some(PathBuf::from(OsString::from_vec(octets)))
}

/// Dossier personnel d'un utilisateur (`None` : l'utilisateur courant).
fn dossier_utilisateur(nom: Option<&str>) -> Option<OsString> {
    let mut tampon = vec![0u8; 4096];
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut resultat: *mut libc::passwd = std::ptr::null_mut();
    let code = match nom {
        Some(n) => {
            let c = CString::new(n).ok()?;
            // SAFETY : pointeurs valides pour la durée de l'appel ; version réentrante.
            unsafe {
                libc::getpwnam_r(
                    c.as_ptr(),
                    &mut pw,
                    tampon.as_mut_ptr().cast(),
                    tampon.len(),
                    &mut resultat,
                )
            }
        }
        None => unsafe {
            libc::getpwuid_r(
                libc::getuid(),
                &mut pw,
                tampon.as_mut_ptr().cast(),
                tampon.len(),
                &mut resultat,
            )
        },
    };
    if code != 0 || resultat.is_null() || pw.pw_dir.is_null() {
        return None;
    }
    // SAFETY : `pw_dir` pointe dans `tampon`, texte terminé par NUL.
    let dir = unsafe { CStr::from_ptr(pw.pw_dir) };
    Some(OsStr::from_bytes(dir.to_bytes()).to_os_string())
}

/// Nombre (entier ou flottant, jamais un booléen) dans [mini, maxi]. Les bornes
/// sont testées avant la finitude, comme en Python (`nan` échoue la comparaison).
fn borne(
    valeur: Option<&toml::Value>,
    defaut: f64,
    nom: &str,
    mini: f64,
    maxi: f64,
) -> Result<f64, String> {
    let v = match valeur {
        None => defaut,
        Some(toml::Value::Integer(n)) => *n as f64,
        Some(toml::Value::Float(f)) => *f,
        Some(_) => return Err(format!("{nom} doit être un nombre")),
    };
    if !(mini <= v && v <= maxi) {
        return Err(format!("{nom} doit être compris entre {mini} et {maxi}"));
    }
    if !v.is_finite() {
        return Err(format!("{nom} doit être fini"));
    }
    Ok(v)
}

/// Date de modification en nanosecondes ; `None` si le fichier est inaccessible.
fn mtime(chemin: &Path) -> Option<i128> {
    let m = std::fs::metadata(chemin).ok()?;
    Some(i128::from(m.mtime()) * 1_000_000_000 + i128::from(m.mtime_nsec()))
}

/// Recharge la config quand la date de modification du fichier change.
pub struct ConfigSurveillee {
    pub chemin: PathBuf,
    pub valeur: Config,
    mtime: Option<i128>,
}

impl ConfigSurveillee {
    pub fn new(chemin: PathBuf) -> Self {
        let mtime = mtime(&chemin);
        let valeur = charger(&chemin);
        ConfigSurveillee {
            chemin,
            valeur,
            mtime,
        }
    }

    pub fn recharger_si_change(&mut self) -> bool {
        let nouveau = mtime(&self.chemin);
        if nouveau == self.mtime {
            return false;
        }
        self.mtime = nouveau;
        self.valeur = charger(&self.chemin);
        true
    }
}

/// Texte de la config neuve, écrit par `install` (spec 18.4). Il ne vaut pas
/// `Config::default()` : Runa y est active.
pub const CONFIG_PAR_DEFAUT: &str = concat!(
    "# Configuration de discord-rich-claude.\n",
    "# ID de l'application Discord : Developer Portal > General Information > Application ID.\n",
    "client_id = \"\"\n",
    "inactif_apres_min = 10\n",
    "masquer_apres_min = 60\n",
    "rotation_s = 20\n",
    "personnage = \"Runa\"\n",
    "\n",
    "[projets]\n",
    "# Refusé par défaut : seuls ces dossiers (chemins complets) affichent leur nom.\n",
    "autorises = []\n",
    "\n",
    "[personnages.\"Runa\"]\n",
    "reflechit = \"https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/reflechit.gif\"\n",
    "construit = \"https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/construit.gif\"\n",
    "pilote = \"https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/pilote.gif\"\n",
    "attend = \"https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/attend.gif\"\n",
    "dort = \"https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/dort.gif\"\n",
);

/// Création exclusive, 0600 : la config contiendra des chemins de projets.
///
/// `create_new` (`O_EXCL` avec `O_CREAT`) échoue si `chemin` existe déjà, même
/// comme lien symbolique pendant (vers une cible absente) : jamais suivi ni
/// écrasé.
pub fn creer_config_par_defaut(chemin: &Path) -> io::Result<bool> {
    if let Some(parent) = chemin.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut f = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(chemin)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e),
    };
    f.write_all(CONFIG_PAR_DEFAUT.as_bytes())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::time::Duration;

    #[test]
    fn toml_invalide_journalise_la_ligne_sans_le_contenu() {
        let texte = "client_id = \"1\"\n[projets]\nautorises = [\"/secret/prive\" \"x\"]\n";
        let e = texte.parse::<toml::Table>().unwrap_err();
        let d = description_toml_invalide(texte, &e);
        assert_eq!(d, "TOML invalide (ligne 3)");
        assert!(!d.contains("secret"));
    }

    fn ecrire(chemin: &Path, texte: &str) -> PathBuf {
        std::fs::write(chemin, texte).unwrap();
        chemin.to_path_buf()
    }

    fn dossier() -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let r = t.path().canonicalize().unwrap();
        (t, r)
    }

    #[test]
    fn test_config_absente_refuse_tout() {
        let (_t, d) = dossier();
        assert_eq!(charger(&d.join("absente.toml")), Config::default());
    }

    #[test]
    fn test_config_complete() {
        let (_t, d) = dossier();
        let projet = d.join("projet");
        std::fs::create_dir(&projet).unwrap();
        let f = ecrire(
            &d.join("config.toml"),
            &format!(
                "client_id = \"123\"\ninactif_apres_min = 5\nrotation_s = 30\n\
                 [projets]\nautorises = [\"{}\"]\n",
                projet.display()
            ),
        );
        assert_eq!(
            charger(&f),
            Config {
                client_id: Some("123".into()),
                inactif_apres_min: 5.0,
                masquer_apres_min: 60.0,
                rotation_s: 30.0,
                projets_autorises: vec![projet.canonicalize().unwrap()],
                alias: BTreeMap::new(),
                ..Config::default()
            }
        );
    }

    #[test]
    fn test_client_id_entier_accepte() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "client_id = 1234567890123456789\n");
        assert_eq!(
            charger(&f).client_id.as_deref(),
            Some("1234567890123456789")
        );
    }

    #[test]
    fn test_client_id_vide_vaut_absent() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "client_id = \"\"\n");
        assert_eq!(charger(&f).client_id, None);
    }

    #[test]
    fn client_id_booleen_refuse_tout() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "client_id = true\nrotation_s = 30\n");
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_toml_invalide_refuse_tout() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "client_id = \n");
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_type_invalide_refuse_tout() {
        let (_t, d) = dossier();
        let f = ecrire(
            &d.join("c.toml"),
            "client_id = \"1\"\nrotation_s = \"vite\"\n",
        );
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_booleen_refuse_comme_nombre() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "inactif_apres_min = true\n");
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_valeur_non_positive_refuse_tout() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "inactif_apres_min = 0\n");
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_chemin_relatif_refuse_tout() {
        let (_t, d) = dossier();
        let f = ecrire(
            &d.join("c.toml"),
            "[projets]\nautorises = [\"relatif/projet\"]\n",
        );
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_encodage_invalide_refuse_tout() {
        let (_t, d) = dossier();
        let f = d.join("c.toml");
        std::fs::write(&f, b"client_id = \"\xff\xfe bad\"\n").unwrap();
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_chemin_utilisateur_inconnu_refuse_tout() {
        let (_t, d) = dossier();
        let f = ecrire(
            &d.join("c.toml"),
            "[projets]\nautorises = [\"~nonexistentuser999/projet\"]\n",
        );
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn tilde_passe_par_home() {
        let home = OsStr::new("/h/moi");
        assert_eq!(
            developper_tilde("~", Some(home)),
            Some(PathBuf::from("/h/moi"))
        );
        assert_eq!(
            developper_tilde("~/p", Some(home)),
            Some(PathBuf::from("/h/moi/p"))
        );
        assert_eq!(developper_tilde("~nonexistentuser999", Some(home)), None);
        assert_eq!(
            developper_tilde("/a/~b", Some(home)),
            Some(PathBuf::from("/a/~b"))
        );
    }

    #[test]
    fn test_valeur_non_finie_refuse_tout() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "inactif_apres_min = nan\n");
        assert_eq!(charger(&f), Config::default());
        let f = ecrire(&d.join("c2.toml"), "rotation_s = inf\n");
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_entier_enorme_refuse_tout_sans_lever() {
        let (_t, d) = dossier();
        let f = ecrire(
            &d.join("c.toml"),
            &format!("inactif_apres_min = 1{}\n", "0".repeat(309)),
        );
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_rotation_s_enorme_refuse_tout_sans_lever() {
        let (_t, d) = dossier();
        let f = ecrire(
            &d.join("c.toml"),
            &format!("rotation_s = 1{}\n", "0".repeat(309)),
        );
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_rotation_s_minuscule_hors_bornes_refuse_tout() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "rotation_s = 1e-320\n");
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_rotation_s_hors_bornes_5_3600() {
        let (_t, d) = dossier();
        for valeur in [4, 3601] {
            let f = ecrire(&d.join("c.toml"), &format!("rotation_s = {valeur}\n"));
            assert_eq!(charger(&f), Config::default());
        }
    }

    #[test]
    fn test_rotation_s_aux_bornes_acceptee() {
        let (_t, d) = dossier();
        for valeur in [5, 3600] {
            let f = ecrire(&d.join("c.toml"), &format!("rotation_s = {valeur}\n"));
            assert_eq!(charger(&f).rotation_s, f64::from(valeur));
        }
    }

    #[test]
    fn test_inactif_apres_min_hors_bornes_1_1440() {
        let (_t, d) = dossier();
        for valeur in [0, 1441] {
            let f = ecrire(
                &d.join("c.toml"),
                &format!("inactif_apres_min = {valeur}\n"),
            );
            assert_eq!(charger(&f), Config::default());
        }
    }

    #[test]
    fn test_inactif_apres_min_aux_bornes_acceptee() {
        let (_t, d) = dossier();
        for valeur in [1, 1440] {
            let f = ecrire(
                &d.join("c.toml"),
                &format!("inactif_apres_min = {valeur}\n"),
            );
            assert_eq!(charger(&f).inactif_apres_min, f64::from(valeur));
        }
    }

    #[test]
    fn test_client_id_absent_garde_la_liste_blanche() {
        let (_t, d) = dossier();
        let projet = d.join("p");
        std::fs::create_dir(&projet).unwrap();
        let f = ecrire(
            &d.join("c.toml"),
            &format!("[projets]\nautorises = [\"{}\"]\n", projet.display()),
        );
        let c = charger(&f);
        assert_eq!(c.client_id, None);
        assert_eq!(c.projets_autorises, vec![projet.canonicalize().unwrap()]);
    }

    #[test]
    fn test_rechargement_seulement_si_le_fichier_change() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "client_id = \"1\"\n");
        let mut cs = ConfigSurveillee::new(f.clone());
        assert_eq!(cs.valeur.client_id.as_deref(), Some("1"));
        assert!(!cs.recharger_si_change());
        ecrire(&f, "client_id = \"2\"\n");
        let m = std::fs::metadata(&f).unwrap().modified().unwrap();
        let fichier = OpenOptions::new().write(true).open(&f).unwrap();
        fichier.set_modified(m + Duration::from_secs(1)).unwrap();
        assert!(cs.recharger_si_change());
        assert_eq!(cs.valeur.client_id.as_deref(), Some("2"));
    }

    #[test]
    fn test_rechargement_quand_le_fichier_disparait() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "client_id = \"1\"\n");
        let mut cs = ConfigSurveillee::new(f.clone());
        std::fs::remove_file(&f).unwrap();
        assert!(cs.recharger_si_change());
        assert_eq!(cs.valeur, Config::default());
    }

    #[test]
    fn test_config_par_defaut_creee_et_refuse_tout() {
        let (_t, d) = dossier();
        let f = d.join("sous").join("config.toml");
        assert!(creer_config_par_defaut(&f).unwrap());
        assert_eq!(charger(&f), config_neuve());
    }

    #[test]
    fn test_config_par_defaut_n_ecrase_pas() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("config.toml"), "client_id = \"1\"\n");
        assert!(!creer_config_par_defaut(&f).unwrap());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "client_id = \"1\"\n");
    }

    #[test]
    fn test_config_par_defaut_creee_en_0600() {
        let (_t, d) = dossier();
        let f = d.join("config.toml");
        assert!(creer_config_par_defaut(&f).unwrap());
        let mode = std::fs::metadata(&f).unwrap().permissions().mode();
        assert_eq!(mode & 0o7777, 0o600);
    }

    #[test]
    fn test_config_par_defaut_lien_symbolique_pendant_refuse_sans_toucher_la_cible() {
        let (_t, d) = dossier();
        let cible = d.join("cible-absente.toml");
        let lien = d.join("config.toml");
        symlink(&cible, &lien).unwrap();
        assert!(!creer_config_par_defaut(&lien).unwrap());
        assert!(!cible.exists());
    }

    #[test]
    fn test_masquer_apres_min_defaut() {
        let (_t, d) = dossier();
        assert_eq!(charger(&d.join("absente.toml")).masquer_apres_min, 60.0);
    }

    #[test]
    fn test_masquer_apres_min_valeur_valide_lue() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "masquer_apres_min = 30\n");
        assert_eq!(charger(&f).masquer_apres_min, 30.0);
    }

    #[test]
    fn test_masquer_apres_min_hors_bornes_1_1440() {
        let (_t, d) = dossier();
        for valeur in [0, 1441] {
            let f = ecrire(
                &d.join("c.toml"),
                &format!("masquer_apres_min = {valeur}\n"),
            );
            assert_eq!(charger(&f), Config::default());
        }
    }

    #[test]
    fn test_masquer_apres_min_aux_bornes_acceptee() {
        let (_t, d) = dossier();
        for valeur in [1, 1440] {
            let f = ecrire(
                &d.join("c.toml"),
                &format!("masquer_apres_min = {valeur}\n"),
            );
            assert_eq!(charger(&f).masquer_apres_min, f64::from(valeur));
        }
    }

    #[test]
    fn test_masquer_apres_min_chaine_refuse_tout() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "masquer_apres_min = \"60\"\n");
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_masquer_apres_min_booleen_refuse_tout() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "masquer_apres_min = true\n");
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_masquer_apres_min_non_fini_refuse_tout() {
        let (_t, d) = dossier();
        let f = ecrire(&d.join("c.toml"), "masquer_apres_min = nan\n");
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn test_masquer_apres_min_enorme_refuse_tout_sans_lever() {
        let (_t, d) = dossier();
        let f = ecrire(
            &d.join("c.toml"),
            &format!("masquer_apres_min = 1{}\n", "0".repeat(400)),
        );
        assert_eq!(charger(&f), Config::default());
    }

    #[test]
    fn config_par_defaut_texte_exact() {
        assert_eq!(
            CONFIG_PAR_DEFAUT,
            "# Configuration de discord-rich-claude.\n\
             # ID de l'application Discord : Developer Portal > General Information > Application ID.\n\
             client_id = \"\"\n\
             inactif_apres_min = 10\n\
             masquer_apres_min = 60\n\
             rotation_s = 20\n\
             personnage = \"Runa\"\n\
             \n\
             [projets]\n\
             # Refusé par défaut : seuls ces dossiers (chemins complets) affichent leur nom.\n\
             autorises = []\n\
             \n\
             [personnages.\"Runa\"]\n\
             reflechit = \"https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/reflechit.gif\"\n\
             construit = \"https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/construit.gif\"\n\
             pilote = \"https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/pilote.gif\"\n\
             attend = \"https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/attend.gif\"\n\
             dort = \"https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/dort.gif\"\n"
        );
    }

    fn table(texte: &str) -> toml::Table {
        texte.parse::<toml::Table>().unwrap()
    }

    #[test]
    fn pack_livre_cinq_humeurs_sans_defaut() {
        let pack = pack_livre();
        assert_eq!(pack.defaut, None);
        assert_eq!(pack.humeurs.len(), 5);
        for h in Humeur::TOUTES {
            let url = pack.image(h).unwrap();
            assert_eq!(
                url,
                format!(
                    "https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/{}.gif",
                    h.cle()
                )
            );
            assert!(url_valide(url), "{url}");
        }
    }

    #[test]
    fn pack_livre_vise_un_tag() {
        for h in Humeur::TOUTES {
            let url = pack_livre().image(h).unwrap().to_string();
            // https: / (vide) / hôte / compte / dépôt / référence / …
            let reference = url.split('/').nth(5).unwrap();
            let numero = reference.strip_prefix("runa-v").expect("un tag runa-v<n>");
            assert!(
                !numero.is_empty() && numero.chars().all(|c| c.is_ascii_digit()),
                "{reference}"
            );
        }
    }

    #[test]
    fn config_neuve_runa_active() {
        let c = valider(&table(CONFIG_PAR_DEFAUT), None).unwrap();
        assert_eq!(c, config_neuve());
        for h in Humeur::TOUTES {
            assert_eq!(c.image_personnage(h), pack_livre().image(h));
        }
    }

    /// La config neuve de la spec 18.4 : aucun projet, pas de `client_id`,
    /// Runa active.
    fn config_neuve() -> Config {
        Config {
            personnage: Some(NOM_PACK_LIVRE.to_string()),
            personnages: BTreeMap::from([(NOM_PACK_LIVRE.to_string(), pack_livre())]),
            ..Config::default()
        }
    }

    #[test]
    fn alias_lu_et_associe_au_chemin_resolu() {
        let (_t, d) = dossier();
        let p = d.join("p");
        std::fs::create_dir(&p).unwrap();
        let t = table(&format!(
            "[projets]\nautorises = [\"{0}\"]\n[projets.alias]\n\"{0}\" = \"Joli\"\n",
            p.display()
        ));
        let c = valider(&t, Some(d.as_os_str())).unwrap();
        let attendu = BTreeMap::from([(p.canonicalize().unwrap(), "Joli".to_string())]);
        assert_eq!(c.alias, attendu);
    }

    #[test]
    fn alias_cle_ecrite_en_tilde() {
        let (_t, d) = dossier();
        let p = d.join("p");
        std::fs::create_dir(&p).unwrap();
        let t = table(&format!(
            "[projets]\nautorises = [\"{}\"]\n[projets.alias]\n\"~/p\" = \"Joli\"\n",
            p.display()
        ));
        let c = valider(&t, Some(d.as_os_str())).unwrap();
        assert_eq!(
            c.alias,
            BTreeMap::from([(p.canonicalize().unwrap(), "Joli".to_string())])
        );
    }

    #[test]
    fn alias_pour_chemin_non_autorise_refuse_tout() {
        let (_t, d) = dossier();
        let p = d.join("p");
        let q = d.join("q");
        std::fs::create_dir(&p).unwrap();
        std::fs::create_dir(&q).unwrap();
        let t = table(&format!(
            "[projets]\nautorises = [\"{}\"]\n[projets.alias]\n\"{}\" = \"Joli\"\n",
            p.display(),
            q.display()
        ));
        assert_eq!(
            valider(&t, Some(d.as_os_str())),
            Err("alias pour un chemin non autorisé".to_string())
        );
    }

    #[test]
    fn alias_hors_regles_refuse_tout() {
        let (_t, d) = dossier();
        let p = d.join("p");
        std::fs::create_dir(&p).unwrap();
        let valeurs = [
            "\"\"".to_string(),
            "\" X\"".to_string(),
            "\"X \"".to_string(),
            format!("\"{}\"", "a".repeat(33)),
            "\"a\\nb\"".to_string(),
            "\"a\\u0007b\"".to_string(),
            "42".to_string(),
        ];
        for v in valeurs {
            let t = table(&format!(
                "[projets]\nautorises = [\"{0}\"]\n[projets.alias]\n\"{0}\" = {1}\n",
                p.display(),
                v
            ));
            assert_eq!(
                valider(&t, Some(d.as_os_str())),
                Err("alias invalide".to_string()),
                "valeur {v}"
            );
        }
    }

    #[test]
    fn alias_cle_relative_refuse_sans_citer_le_chemin() {
        let (_t, d) = dossier();
        let t = table("[projets.alias]\n\"relatif/secret\" = \"Joli\"\n");
        assert_eq!(
            valider(&t, Some(d.as_os_str())),
            Err("alias pour un chemin non autorisé".to_string())
        );
    }

    #[test]
    fn alias_32_caracteres_accentues_accepte() {
        let (_t, d) = dossier();
        let p = d.join("p");
        std::fs::create_dir(&p).unwrap();
        let t = table(&format!(
            "[projets]\nautorises = [\"{0}\"]\n[projets.alias]\n\"{0}\" = \"{1}\"\n",
            p.display(),
            "é".repeat(32)
        ));
        assert!(valider(&t, Some(d.as_os_str())).is_ok());
    }

    #[test]
    fn alias_table_non_table_refuse_tout() {
        let (_t, d) = dossier();
        let t = table("[projets]\nalias = \"x\"\n");
        assert!(valider(&t, Some(d.as_os_str())).is_err());
    }

    #[test]
    fn config_sans_alias_a_une_table_vide() {
        let (_t, d) = dossier();
        let t = table("[projets]\nautorises = []\n");
        assert!(valider(&t, Some(d.as_os_str())).unwrap().alias.is_empty());
    }

    fn lire(texte: &str) -> Result<Config, String> {
        valider(&texte.parse::<toml::Table>().unwrap(), None)
    }

    #[test]
    fn pack_lu() {
        let c = lire(
            r#"
            personnage = "Chara"

            [personnages.Chara]
            defaut = "https://exemple.org/chara.gif"
            pilote = "https://exemple.org/chara-pilote.gif"
            dort   = "https://exemple.org/chara-dort.gif"
            "#,
        )
        .unwrap();
        assert_eq!(c.personnage.as_deref(), Some("Chara"));
        assert_eq!(
            c.image_personnage(Humeur::Pilote),
            Some("https://exemple.org/chara-pilote.gif")
        );
        assert_eq!(
            c.image_personnage(Humeur::Construit),
            Some("https://exemple.org/chara.gif")
        );
    }

    #[test]
    fn humeur_sans_image_ni_defaut() {
        let c = lire(
            "personnage = \"Chara\"\n[personnages.Chara]\ndort = \"https://exemple.org/dort.gif\"\n",
        )
        .unwrap();
        assert_eq!(c.image_personnage(Humeur::Attend), None);
        assert_eq!(
            c.image_personnage(Humeur::Dort),
            Some("https://exemple.org/dort.gif")
        );
    }

    #[test]
    fn sans_personnage_aucune_image() {
        let packs = "[personnages.Chara]\ndefaut = \"https://exemple.org/chara.gif\"\n";
        for tete in ["", "personnage = \"\"\n"] {
            let c = lire(&format!("{tete}{packs}")).unwrap();
            assert_eq!(c.personnage, None);
            assert_eq!(c.personnages.len(), 1);
            for h in Humeur::TOUTES {
                assert_eq!(c.image_personnage(h), None);
            }
        }
    }

    #[test]
    fn personnage_inconnu_refuse_tout() {
        let texte =
            "personnage = \"chara\"\n[personnages.Chara]\ndefaut = \"https://exemple.org/c.gif\"\n";
        assert_eq!(lire(texte), Err("personnage inconnu".to_string()));
    }

    #[test]
    fn pack_hors_regles_refuse_tout() {
        let u = "\"https://exemple.org/x.gif\"";
        let invalide = "pack de personnage invalide";
        let cas = [
            ("[personnages.X]\n".to_string(), invalide),
            (format!("[personnages.X]\nreflechi = {u}\n"), invalide),
            (format!("[personnages]\nX = {u}\n"), invalide),
            (format!("[personnages.\" X\"]\ndefaut = {u}\n"), invalide),
            (
                format!("[personnages.{}]\ndefaut = {u}\n", "x".repeat(33)),
                invalide,
            ),
            (
                "personnages = \"x\"\n".to_string(),
                "[personnages] doit être une table",
            ),
            (
                "personnage = 3\n".to_string(),
                "personnage doit être un texte",
            ),
        ];
        for (texte, message) in cas {
            assert_eq!(lire(&texte), Err(message.to_string()), "{texte}");
        }
    }

    #[test]
    fn url_valide_cas() {
        let longue = |n: usize| format!("https://{}", "a".repeat(n - "https://".len()));
        assert!(url_valide("https://a"));
        assert!(url_valide(&longue(256)));
        for acceptee in [
            "https://1a.exemple.org/x.gif",
            "https://a.b:8080/c.gif",
            "https://a.b/c@d.gif",
            "https://a.b/c?d=e@f",
        ] {
            assert!(url_valide(acceptee), "{acceptee:?}");
        }
        for refusee in [
            "",
            "https://",
            "https:///x.gif",
            "http://a.b/c.gif",
            "file:///tmp/a.gif",
            &longue(257),
            "https://a.b/c d.gif",
            "https://a.b/é.gif",
            "https://a.b/c\n",
            "https://?x",
            "https://#x",
            "https://:80/a.gif",
            "https://@",
            "https://a@",
            "https://nom:motdepasse@hote/a.gif",
            "https://nom@hote",
            "https://.a.b/c.gif",
            "https://-a.b/c.gif",
        ] {
            assert!(!url_valide(refusee), "{refusee:?}");
        }
    }

    #[test]
    fn url_hors_regles_refuse_tout() {
        for valeur in ["42", "\"http://a.b/c.gif\""] {
            assert_eq!(
                lire(&format!("[personnages.X]\ndefaut = {valeur}\n")),
                Err("URL de personnage invalide".to_string()),
                "{valeur}"
            );
        }
    }

    #[test]
    fn messages_d_erreur_sans_nom_ni_url() {
        let e = lire("[personnages.Secret]\ndefaut = \"http://prive.exemple.org/x.gif\"\n")
            .unwrap_err();
        assert!(!e.contains("Secret"), "{e}");
        assert!(!e.contains("prive"), "{e}");
    }
}
