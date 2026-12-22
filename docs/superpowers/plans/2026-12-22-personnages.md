# Personnages — plan d'implémentation

> **Pour les agents :** sous-skill requise : superpowers:subagent-driven-development (recommandée) ou superpowers:executing-plans, tâche par tâche. Les étapes utilisent des cases à cocher (`- [ ]`).

**But :** la grande image de la carte Discord devient un personnage qui change avec l'humeur de Claude, choisi ou ajouté depuis la barre de menus.

**Architecture :** l'activité d'une session devient un type fermé (`sessions`), d'où se déduit une humeur parmi cinq. La config gagne `personnage` et des packs `[personnages.<nom>]` d'URL par humeur (`config`), que `carte` applique sans entrée-sortie et que `presence` envoie. `projets` garde ces packs quand il réécrit `config.toml` et porte les deux opérations (choisir, ajouter) ; `edition` les enchaîne avec les dialogues ; `menu` gagne le sous-menu « Personnage ».

**Pile :** Rust 2024, toml 0.8, tray-icon 0.19 (muda 0.15.3), tao 0.31, `/usr/bin/osascript`.

**Spec :** `docs/superpowers/specs/2026-09-18-discord-rich-claude-design.md`, section 16 (elle fait foi), avec 4.2, 4.3, 5, 7.1, 15.2 et 15.3. Les faits Discord de 16.2 sont déjà sondés : aucune tâche de sonde.

## Contraintes globales

- Tout en français : code, tests, libellés, commits. Libellés de la spec 16.6, au caractère près (`…` est un seul caractère U+2026).
- Aucune crate ajoutée. Liste fermée : serde, serde_json, indexmap, toml, chrono, similar, libc, log, tray-icon, tao, ctrlc ; tempfile en dev.
- Aucun accès réseau : le daemon passe une URL à Discord, il ne la charge jamais.
- `sessions` et `carte` restent sans entrée-sortie.
- URL d'image : commence par `https://` suivi d'un hôte non vide, 256 caractères au plus, ASCII imprimable sans espace. Rien d'autre ne part à Discord.
- Config invalide : comportement de 7.1, rien d'affiché. Une faute dans un pack, même inactif, rend la config invalide.
- Journal : ni nom de pack ni URL dans un message, seulement le genre d'erreur.
- Aucune image dans le dépôt. Les tests n'utilisent que des URL factices (`https://exemple.org/…`).
- Les tests ne touchent jamais les vrais chemins (`~/.claude`, `~/.config`, `~/Library`, `~/Applications`, `~/.local/bin`) : `tempfile` partout, `home: Option<&OsStr>` passé en paramètre, `HOME` jamais lu dans un test. Aucun test ne lance le vrai `osascript` : `Lanceur` injecté. Discord est mocké.
- Aucun test n'appelle `principal` ni `principal_vers` sans argument.
- Noms de tests : un test nouveau n'a pas de préfixe `test_` ; un test existant garde son nom.
- Les textes saisis passent à `osascript` en arguments (`on run argv`), jamais dans une ligne `-e`.
- `config.toml` écrit par le menu : 0600, atomique, jamais à travers un lien symbolique.
- Branche `feature/personnages`. Un commit par tâche, terminé par la ligne d'attribution de la session qui l'écrit. Jamais `git add -A`.
- Vérification de chaque tâche : `export PATH="$HOME/.cargo/bin:$PATH"; cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check`. Le rapport donne le nombre de tests passés et le nombre d'échecs, jamais « tests OK ».
- Chaque test nouveau est vu échouer avant le code qui le fait passer.

## Points de revue

1. Faute dans un pack que personne n'utilise : toute la carte s'éteint, et le journal ne doit citer ni le nom du pack ni l'URL. Tests : tâche 2 `pack_hors_regles_refuse_tout`, `messages_d_erreur_sans_nom_ni_url`.
2. Nom de pack à caractères spéciaux (`"`, `\`, `.`, espace, `é`, emoji, `&`) : un aller-retour menu → `config.toml` → daemon rend le même nom. Test : tâche 4 `aller_retour_nom_a_caracteres_speciaux`.
3. Adresse collée avec des espaces ou un retour à la ligne autour : acceptée une fois rognée. Adresse de 257 caractères ou en `file://` : refusée avec l'alerte, fichier intact. Tests : tâche 4 `ajouter_personnage_cas`, tâche 5 `ajouter_personnage_adresse_invalide_alerte`.
4. Config modifiée à la main pendant le dialogue d'adresse : l'ajout s'applique à la config relue, la modification manuelle est gardée. Test : tâche 5 `ajout_garde_une_modification_concurrente`.
5. Clic sur un personnage retiré à la main depuis la construction du menu, ou sur la ligne déjà cochée : rien n'est écrit, aucune alerte, et la coche revient sur le personnage de la config. Tests : tâche 5 `choisir_personnage_disparu_ne_fait_rien`, `choisir_le_personnage_deja_actif_n_ecrit_rien` ; la coche elle-même se vérifie à la main en tâche 7 (muda n'est pas testable sans interface).

---

### Tâche 1 : activité en type fermé, humeur

**Fichiers :**
- Modifier : `src/sessions.rs` (constantes de libellé, `libelle_outil`, `Session.activite`, `activite_affichee`, `Registre::appliquer`, tests)
- Modifier : `src/carte.rs:233-234` (appelant de `activite_affichee`)

**Interfaces :**
- Produit, dans `sessions` :
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)] pub enum Humeur { Reflechit, Construit, Pilote, Attend, Dort }` (cet ordre de déclaration sert au rendu de la tâche 4).
  - `impl Humeur { pub const TOUTES: [Humeur; 5]; pub fn cle(self) -> &'static str }` : `TOUTES` dans l'ordre de déclaration ; clés `reflechit`, `construit`, `pilote`, `attend`, `dort`.
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Activite { Reflechit, AttendReponse, AttendValidation, Travaille, EcritCode, LanceCommande, LitCode, ChercheWeb, PiloteDesSousAgents, PiloteSousAgents(usize), Inactif }`.
  - `impl Activite { pub fn libelle(self) -> String; pub fn humeur(self) -> Humeur }` : deux `match` exhaustifs, sans bras `_`. Une variante ajoutée sans humeur ne compile plus (spec 16.3).
  - `pub fn activite_outil(tool_name: Option<&str>) -> Activite` remplace `libelle_outil`.
  - `Session.activite: Activite` (était `String`).
  - `pub fn activite_affichee(s: &Session, maintenant: f64, inactif_apres_s: f64) -> Activite` (rendait `String`) ; mêmes priorités qu'aujourd'hui.
- Les constantes `REFLECHIT`, `ATTEND_REPONSE`, `ATTEND_VALIDATION`, `INACTIF`, `TRAVAILLE` disparaissent : elles ne servent que dans `sessions.rs`.

- [ ] **Étape 1 : écrire les tests qui échouent** (`src/sessions.rs`)
  - `chaque_activite_a_son_libelle_et_son_humeur` : pour chaque ligne, `a.libelle() == libelle` et `a.humeur() == humeur`.

    | Activité | Libellé | Humeur |
    |---|---|---|
    | `Inactif` | `Inactif` | `Dort` |
    | `PiloteSousAgents(1)` | `Pilote 1 sous-agent` | `Pilote` |
    | `PiloteSousAgents(3)` | `Pilote 3 sous-agents` | `Pilote` |
    | `PiloteDesSousAgents` | `Pilote des sous-agents` | `Pilote` |
    | `AttendValidation` | `Attend ta validation` | `Attend` |
    | `AttendReponse` | `Attend ta réponse` | `Attend` |
    | `Reflechit` | `Réfléchit` | `Reflechit` |
    | `LitCode` | `Lit le code` | `Reflechit` |
    | `ChercheWeb` | `Cherche sur le web` | `Reflechit` |
    | `EcritCode` | `Écrit du code` | `Construit` |
    | `LanceCommande` | `Lance une commande` | `Construit` |
    | `Travaille` | `Travaille` | `Construit` |

  - `cles_des_humeurs` : `Humeur::TOUTES.map(Humeur::cle) == ["reflechit", "construit", "pilote", "attend", "dort"]`.
  - `activite_outil_par_outil` : `Edit`, `Write`, `NotebookEdit` → `EcritCode` ; `Bash` → `LanceCommande` ; `Read`, `Grep`, `Glob` → `LitCode` ; `WebSearch`, `WebFetch` → `ChercheWeb` ; `Agent` → `PiloteDesSousAgents` ; `mcp__x__y` et `None` → `Travaille`.
  - Tests existants : chaque comparaison d'une activité à un texte devient une comparaison de `.libelle()` au même texte. Aucun texte attendu ne change : c'est la preuve que les libellés sont inchangés.
- [ ] **Étape 2 : lancer `cargo test sessions`**, attendu : échec de compilation (`Activite`, `Humeur` absents).
- [ ] **Étape 3 : écrire le code** de l'interface ci-dessus, et dans `carte.rs` remplacer `{activite}` par le libellé de l'activité rendue.
- [ ] **Étape 4 : lancer la vérification complète**, attendu : tout passe, les tests de `carte` et d'intégration inchangés passent sans retouche de leurs textes attendus.
- [ ] **Étape 5 : commit** `refactor(sessions): activité en type fermé, humeur par activité`.

### Tâche 2 : packs de personnage dans la config

**Fichiers :**
- Modifier : `src/config.rs` (`Config`, `Default`, `valider`, nouvelles fonctions, tests)
- Modifier : les littéraux `Config { … }` des tests (`src/carte.rs:436,504,597,687`, `src/config.rs:409`) : ajouter `..Config::default()`.

**Interfaces :**
- Consomme : `sessions::Humeur`, `Humeur::TOUTES`, `Humeur::cle`.
- Produit, dans `config` :
  - `pub const URL_MAX: usize = 256;`
  - `pub fn url_valide(url: &str) -> bool` : préfixe `https://`, puis un premier caractère d'hôte qui n'est pas `/`, au plus `URL_MAX` caractères, tous dans `'!'..='~'`.
  - `#[derive(Clone, Debug, Default, PartialEq, Eq)] pub struct Pack { pub defaut: Option<String>, pub humeurs: BTreeMap<Humeur, String> }`.
  - `impl Pack { pub fn image(&self, humeur: Humeur) -> Option<&str> }` : l'URL de l'humeur, sinon `defaut`.
  - `Config.personnage: Option<String>` et `Config.personnages: BTreeMap<String, Pack>`.
  - `impl Config { pub fn image_personnage(&self, humeur: Humeur) -> Option<&str> }` : l'image du pack actif ; `None` sans personnage.
- Règles de `valider` (spec 16.4), avec ces messages d'erreur exacts :
  - `personnage` absent ou `""` → `None` ; autre chose qu'un texte → `personnage doit être un texte` ;
  - `personnages` autre chose qu'une table → `[personnages] doit être une table` ;
  - nom de pack refusé par `alias_valide`, pack qui n'est pas une table, pack vide, clé hors de `defaut` et des cinq `Humeur::cle` → `pack de personnage invalide` ;
  - valeur qui n'est pas un texte ou refusée par `url_valide` → `URL de personnage invalide` ;
  - `personnage` sans pack du même nom, comparaison exacte → `personnage inconnu`.

- [ ] **Étape 1 : écrire les tests qui échouent** (`src/config.rs`, via `valider(&table, None)`)
  - `pack_lu` : la config d'exemple de la spec 16.4 → `personnage == Some("Chara")` ; `image_personnage(Humeur::Pilote) == Some("https://exemple.org/chara-pilote.gif")` ; `image_personnage(Humeur::Construit) == Some("https://exemple.org/chara.gif")`.
  - `humeur_sans_image_ni_defaut` : pack avec la seule clé `dort` → `image_personnage(Humeur::Attend) == None`, `image_personnage(Humeur::Dort)` rend l'URL.
  - `sans_personnage_aucune_image` : packs présents, `personnage` absent puis `""` → `personnage == None` et `image_personnage(h) == None` pour chaque `h` de `Humeur::TOUTES`.
  - `personnage_inconnu_refuse_tout` : `personnage = "chara"` avec le pack `Chara` → `Err("personnage inconnu")`.
  - `pack_hors_regles_refuse_tout` : chaque cas rend `Err` : pack vide ; clé `reflechi` ; `[personnages] X = "u"` ; nom `" X"` ; nom de 33 caractères ; `personnages = "x"` ; `personnage = 3`.
  - `url_valide_cas` : vrai pour `https://a` et pour une URL d'exactement 256 caractères ; faux pour `""`, `https://`, `https:///x.gif`, `http://a.b/c.gif`, `file:///tmp/a.gif`, une URL de 257 caractères, `https://a.b/c d.gif`, `https://a.b/é.gif`, `https://a.b/c\n`.
  - `url_hors_regles_refuse_tout` : `defaut = 42` puis `defaut = "http://a.b/c.gif"` → `Err("URL de personnage invalide")`.
  - `messages_d_erreur_sans_nom_ni_url` : pack `Secret` avec `defaut = "http://prive.exemple.org/x.gif"` → le message d'erreur ne contient ni `Secret` ni `prive`.
- [ ] **Étape 2 : lancer `cargo test config`**, attendu : échec de compilation (`Pack`, `url_valide` absents).
- [ ] **Étape 3 : écrire le code** de l'interface ci-dessus.
- [ ] **Étape 4 : lancer la vérification complète.**
- [ ] **Étape 5 : commit** `feat(config): packs de personnage, une URL par humeur`.

### Tâche 3 : l'image sur la carte et dans l'envoi

**Fichiers :**
- Modifier : `src/carte.rs` (`Carte`, `construire_carte`, tests)
- Modifier : `src/presence.rs` (`ClientIpc::publier`, aide `carte` des tests, tests)

**Interfaces :**
- Consomme : `activite_affichee(…) -> Activite`, `Activite::libelle`, `Activite::humeur`, `Config::image_personnage`.
- Produit, dans `carte` :
  - `pub const IMAGE_LOGO: &str = "logo";` et `pub const TEXTE_IMAGE: &str = "Claude Code";`
  - `Carte.large_image: String` (était `&'static str`), `Carte.large_text: &'static str` inchangé, nouveau `Carte.small_image: Option<&'static str>`.
  - `construire_carte` : une image pour l'humeur de la session affichée → `large_image` = l'URL, `small_image = Some(IMAGE_LOGO)` ; sinon `large_image = IMAGE_LOGO`, `small_image = None`.
- Produit, dans `presence` : quand `small_image` vaut `Some(cle)`, `assets` porte en plus `"small_image": cle` et `"small_text": TEXTE_IMAGE`. Sinon `assets` garde exactement ses deux clés d'aujourd'hui.

- [ ] **Étape 1 : écrire les tests qui échouent**
  - `src/carte.rs`, `sans_personnage_carte_inchangee` : `large_image == "logo"`, `large_text == "Claude Code"`, `small_image == None`.
  - `src/carte.rs`, `personnage_actif_image_de_l_humeur` : pack `{defaut: D, dort: Z}` actif, session après un `PreToolUse` `Edit` → `large_image == D` et `small_image == Some("logo")` ; même session vue après `inactif_apres_min` → `large_image == Z`.
  - `src/carte.rs`, `sous_agents_donnent_l_humeur_pilote` : pack `{defaut: D, pilote: P}`, session avec un sous-agent en cours → `large_image == P`.
  - `src/carte.rs`, `humeur_sans_image_carte_inchangee` : pack avec la seule clé `dort`, session qui écrit du code → `large_image == "logo"`, `small_image == None`.
  - `src/presence.rs`, dans `publier_envoie_set_activity_avec_la_carte` : ajouter `activite["assets"].as_object().unwrap().len() == 2`.
  - `src/presence.rs`, `publier_avec_badge` : carte avec `large_image = "https://exemple.org/a.gif"` et `small_image = Some("logo")` → `assets.large_image` vaut l'URL, `assets.small_image == "logo"`, `assets.small_text == "Claude Code"`.
  - `src/presence.rs`, `image_differente_est_republiee` : avec `presence_avec` et `FauxClient`, deux cartes de même texte et d'images différentes, soumises à plus de `intervalle_min_s` d'écart → deux publications.
- [ ] **Étape 2 : lancer `cargo test carte presence`**, attendu : échec de compilation (`small_image` absent).
- [ ] **Étape 3 : écrire le code.**
- [ ] **Étape 4 : lancer la vérification complète.**
- [ ] **Étape 5 : commit** `feat(carte): image du personnage selon l'humeur, logo en badge`.

### Tâche 4 : `config.toml` réécrit avec ses packs, choisir et ajouter

**Fichiers :**
- Modifier : `src/projets.rs` (`ErreurEdition`, `ConfigEditable`, `lire`, `rendre`, `relecture_fidele`, nouvelles opérations, tests)

**Interfaces :**
- Consomme : `Config.personnage`, `Config.personnages`, `Pack`, `url_valide`, `alias_valide`, `Humeur::TOUTES`, `Humeur::cle`.
- Produit :
  - `ErreurEdition::PersonnageExistant` → « Ce personnage existe déjà. » ; `ErreurEdition::AdresseInvalide` → « Adresse invalide : elle doit commencer par https:// et faire au plus 256 caractères. » ; `ErreurEdition::PersonnageAbsent` → pas de message (`None`), comme `ProjetAbsent`.
  - `ConfigEditable` garde `personnage: Option<String>` et `personnages: BTreeMap<String, Pack>`, lus depuis la config validée.
  - `pub fn personnages(&self) -> Vec<String>` : noms triés sans tenir compte de la casse, puis par nom exact.
  - `pub fn personnage_actif(&self) -> Option<&str>`.
  - `pub fn nom_personnage_libre(&self, saisi: &str) -> Result<String, ErreurEdition>` : rend `saisi.trim()` ; `NomInvalide` si `alias_valide` le refuse ; `PersonnageExistant` si un pack porte exactement ce nom.
  - `pub fn choisir_personnage(&mut self, nom: Option<&str>) -> Result<bool, ErreurEdition>` : `Ok(false)` si c'est déjà la valeur ; `Err(PersonnageAbsent)` pour un nom sans pack ; sinon change et rend `Ok(true)`.
  - `pub fn ajouter_personnage(&mut self, saisi_nom: &str, saisi_adresse: &str) -> Result<(), ErreurEdition>` : `nom_personnage_libre`, puis `AdresseInvalide` si `url_valide(saisi_adresse.trim())` est faux ; ajoute le pack avec la seule clé `defaut` et le rend actif.
- Rendu (`rendre`, spec 16.7) :
  - `personnage = "<nom>"` sur la ligne qui suit `rotation_s`, seulement s'il y a un personnage actif ;
  - après `[projets.alias]`, un bloc par pack dans l'ordre de la `BTreeMap` : une ligne vide, `[personnages.<cle_toml(nom)>]`, puis `defaut` et les humeurs dans l'ordre de `Humeur::TOUTES`, valeurs écrites par `cle_toml` ;
  - sans personnage ni pack, le texte rendu est celui d'aujourd'hui, à l'octet près.
- `relecture_fidele` compare aussi `personnage` et `personnages`.

- [ ] **Étape 1 : écrire les tests qui échouent** (`src/projets.rs`)
  - `rendu_sans_personnage_inchange` : config sans personnage → `rendre()` ne contient ni `personnage` ni `[personnages`.
  - `edition_de_projet_garde_les_packs` : config avec `personnage` et deux packs ; `ajouter` un projet, `ecrire`, puis `valider` le fichier → `personnage` et `personnages` égaux à ceux d'avant.
  - `rendu_ordre_des_cles` : `personnage = "Chara"` avant `[projets]` ; `[personnages."Chara"]` après `[projets.alias]` et avant `[personnages."Sayori"]` ; dans un pack complet, les clés dans l'ordre `defaut`, `reflechit`, `construit`, `pilote`, `attend`, `dort`.
  - `aller_retour_nom_a_caracteres_speciaux` : pack nommé `Cha"ra \ é 🙂.x & y` → après `ecrire` et `lire`, `personnages()` rend ce nom et `personnage_actif()` aussi.
  - `relecture_refuse_un_pack_perdu` : `relecture_fidele` sur le texte rendu privé de son bloc `[personnages…]` → `false`.
  - `choisir_personnage_cas` : autre pack → `Ok(true)` ; pack déjà actif → `Ok(false)` ; `None` sans personnage → `Ok(false)` ; `None` avec personnage → `Ok(true)` et `personnage_actif() == None` ; nom sans pack → `Err(PersonnageAbsent)`.
  - `ajouter_personnage_cas` : `(" Chara ", " https://exemple.org/c.gif\n")` → pack `Chara` avec `defaut = "https://exemple.org/c.gif"`, actif ; nom déjà pris → `PersonnageExistant` ; nom de 33 caractères → `NomInvalide` ; `file:///x.gif` et une adresse de 257 caractères → `AdresseInvalide`.
  - `personnages_tries_sans_casse` : packs `zoe`, `Abel`, `bob` → `["Abel", "bob", "zoe"]`.
  - `messages_des_erreurs_de_personnage` : les deux textes ci-dessus au caractère près, et `PersonnageAbsent.message() == None`.
- [ ] **Étape 2 : lancer `cargo test projets`**, attendu : échec de compilation.
- [ ] **Étape 3 : écrire le code.**
- [ ] **Étape 4 : lancer la vérification complète.**
- [ ] **Étape 5 : commit** `feat(projets): config.toml réécrit avec ses packs, choisir et ajouter un personnage`.

### Tâche 5 : dialogues et enchaînement

**Fichiers :**
- Modifier : `src/dialogues.rs` (`demander_nom`, nouvelle fonction, constantes, tests)
- Modifier : `src/edition.rs` (`Action`, `signaler`, `decider`, `editer`, tests)

**Interfaces :**
- Consomme : `ConfigEditable::{nom_personnage_libre, choisir_personnage, ajouter_personnage}`, `config::url_valide`.
- Produit, dans `dialogues` :
  - `pub const QUESTION_NOM_PERSONNAGE: &str = "Nom du personnage :";`
  - `pub const QUESTION_ADRESSE: &str = "Adresse de l'image (https://…) :";`
  - `pub fn demander_texte(lancer: Lanceur, question: &str, defaut: &str) -> Option<String>` : le dialogue de `demander_nom`, question en paramètre. `demander_nom` l'appelle avec `QUESTION_NOM`.
- Produit, dans `edition` :
  - `Action::ChoisirPersonnage(Option<String>)` et `Action::AjouterPersonnage`.
  - `pub const CONFIG_INVALIDE_PERSONNAGE: &str = "config.toml est invalide : corrige-la avant de changer de personnage.";` : alerte d'une `ConfigInvalide` pour ces deux actions. Les actions de projet gardent le message actuel.
  - `editer` garde sa signature ; `true` : `config.toml` a été écrit.
- Comportement :
  - `ChoisirPersonnage(nom)` : aucun dialogue. `Ok(true)` → écriture, journal « personnage changé depuis le menu ». `Ok(false)` et `PersonnageAbsent` → rien d'écrit, aucune alerte.
  - `AjouterPersonnage` : `demander_texte(QUESTION_NOM_PERSONNAGE, "")`, puis `nom_personnage_libre` (alerte et arrêt en cas d'erreur) ; `demander_texte(QUESTION_ADRESSE, "")`, puis `url_valide` sur l'adresse rognée (alerte `AdresseInvalide` et arrêt) ; relecture de la config, `ajouter_personnage`, écriture, journal « personnage ajouté depuis le menu ».

- [ ] **Étape 1 : écrire les tests qui échouent**
  - `src/dialogues.rs`, `demander_texte_passe_question_et_defaut_en_arguments` : la question et le défaut sont les deux derniers éléments de la commande, aucun n'apparaît dans une ligne `-e`.
  - `src/edition.rs`, avec l'aide `jouer` :
    - `choisir_personnage_ecrit_sans_dialogue` : `ChoisirPersonnage(Some("Sayori"))` → `(true, [])`, fichier relu : personnage `Sayori`, packs intacts.
    - `choisir_aucun_retire_la_cle` : le fichier ne contient plus `personnage =`.
    - `choisir_le_personnage_deja_actif_n_ecrit_rien` : `(false, [])`, fichier identique à l'octet près.
    - `choisir_personnage_disparu_ne_fait_rien` : `(false, [])`, fichier identique.
    - `ajouter_personnage_ecrit_le_pack_et_l_active` : réponses `["Chara", "https://exemple.org/c.gif"]` → `true` ; premier appel avec l'argument `Nom du personnage :`, second avec `Adresse de l'image (https://…) :` ; fichier relu : pack `Chara`, `defaut` à cette adresse, actif.
    - `ajouter_personnage_annule_a_chaque_etape` : `[annule()]` puis `["Chara", annule()]` → `false`, fichier identique.
    - `ajouter_personnage_nom_pris_alerte_avant_l_adresse` : pack `Chara` présent, réponses `["Chara", ""]` → deux appels, le second est l'alerte « Ce personnage existe déjà. », fichier identique.
    - `ajouter_personnage_adresse_invalide_alerte` : réponses `["Chara", "file:///x.gif", ""]` → le troisième appel est l'alerte d'adresse invalide, fichier identique.
    - `config_invalide_alerte_propre_au_personnage` : config invalide ; `ChoisirPersonnage(Some("X"))` puis `AjouterPersonnage` → une alerte chacun, avec `CONFIG_INVALIDE_PERSONNAGE` ; `Action::Ajouter` garde « …avant de modifier les projets. ».
    - `lien_symbolique_alerte_sans_ecrire_pour_un_personnage` : `config.toml` en lien symbolique ; `ChoisirPersonnage(Some("X"))` → une alerte « config.toml est un lien symbolique : modifie-la à la main. », cible du lien identique.
    - `ajout_garde_une_modification_concurrente` : pendant le dialogue d'adresse (`pendant`, appel 2), un projet est ajouté au fichier à la main → après l'écriture, le fichier relu a ce projet et le nouveau pack.
- [ ] **Étape 2 : lancer `cargo test dialogues edition`**, attendu : échec de compilation.
- [ ] **Étape 3 : écrire le code.**
- [ ] **Étape 4 : lancer la vérification complète.**
- [ ] **Étape 5 : commit** `feat(edition): choisir et ajouter un personnage depuis les dialogues`.

### Tâche 6 : sous-menu « Personnage »

**Fichiers :**
- Modifier : `src/menu.rs` (fonctions pures, `Evt`, `Interface`, `creer_interface`, `lancer_menu`, tests)

**Interfaces :**
- Consomme : `ConfigEditable::{lire, personnages, personnage_actif}`, `Action::{ChoisirPersonnage, AjouterPersonnage}`, `lancer_edition`.
- Produit, hors feature `menu` (testable) :
  - `pub const ID_AUCUN_PERSONNAGE: &str = "personnages:aucun";` et `pub const ID_AJOUTER_PERSONNAGE: &str = "personnages:ajouter";`
  - `pub fn id_personnage(index: usize) -> String` : `personnages:choisir:<index>`.
  - `pub fn lire_id_personnage(id: &str) -> Option<usize>`.
  - `#[derive(Debug, PartialEq, Eq)] pub enum LignesPersonnages { Liste { noms: Vec<String>, actif: Option<String> }, Invalide }`.
  - `pub fn lignes_personnages(config: &Path, home: Option<&OsStr>) -> LignesPersonnages`.
- Produit, sous la feature `menu` :
  - `Interface.personnages: Submenu`, titre « Personnage », ajouté juste après « Projets », avant le séparateur de « Quitter ».
  - `remplir_personnages(sous_menu, lignes, noms_partages)`, sur le modèle de `remplir_projets` :
    - `Liste` : `CheckMenuItem::with_id(ID_AUCUN_PERSONNAGE, "Aucun", true, actif.is_none(), None)` ; s'il y a des packs, un séparateur puis un `CheckMenuItem::with_id(id_personnage(i), texte_menu(nom), true, <coché si actif>, None)` par nom ;
    - `Invalide` : une ligne grisée « config.toml invalide » ;
    - toujours, pour finir : un séparateur et « Ajouter un personnage… » (`ID_AJOUTER_PERSONNAGE`).
  - L'index d'un clic est résolu en nom dans le gestionnaire d'événements, comme pour les projets.
  - `Evt::ProjetsChanges` devient `Evt::ConfigChangee` et reconstruit les deux sous-menus.
  - Tout clic dont l'identifiant commence par `personnages:` lance l'édition s'il y a lieu (`ChoisirPersonnage(None)`, `ChoisirPersonnage(Some(nom))`, `AjouterPersonnage`, rien pour un index périmé), puis reconstruit toujours le sous-menu « Personnage » depuis la config. Raison : `muda` inverse la coche avant de prévenir l'app (spec 16.6).

- [ ] **Étape 1 : écrire les tests qui échouent** (`src/menu.rs`)
  - `id_personnage_aller_retour` : `lire_id_personnage(&id_personnage(7)) == Some(7)`.
  - `lire_id_personnage_refuse_les_autres_ids` : `personnages:aucun`, `personnages:ajouter`, `personnages:choisir:x`, `projets:renommer:0`, `quitter` → `None`.
  - `lignes_personnages_triees_et_actif` : packs `zoe`, `Abel`, personnage `zoe` → `Liste { noms: ["Abel", "zoe"], actif: Some("zoe") }`.
  - `lignes_personnages_sans_pack` : config sans pack, puis fichier absent → `Liste { noms: [], actif: None }`.
  - `lignes_personnages_config_invalide` → `Invalide`.
  - `clic_sans_ecriture_garde_l_actif` : après `editer(&Action::ChoisirPersonnage(Some("zoe")), …)` sur une config où `zoe` est déjà actif (rend `false`), `lignes_personnages` rend toujours `actif: Some("zoe")`.
- [ ] **Étape 2 : lancer `cargo test menu`**, attendu : échec de compilation.
- [ ] **Étape 3 : écrire le code**, fonctions pures puis interface.
- [ ] **Étape 4 : lancer la vérification complète**, puis `cargo build --no-default-features` (le binaire sans menu doit encore compiler).
- [ ] **Étape 5 : commit** `feat(menu): sous-menu Personnage, choisir et ajouter`.

### Tâche 7 : documentation et preuve en vrai

**Fichiers :**
- Modifier : `README.md` (nouvelle section « Personnages » après « Projets » ; une ligne dans « Ce qui s'affiche » et dans « Confidentialité »)
- Modifier : `CLAUDE.md` (lignes `sessions`, `config`, `projets`, `menu` de « Structure » ; une règle)

- [ ] **Étape 1 : README.** Section « Personnages » : l'exemple de config de la spec 16.4 ; les cinq humeurs et leurs activités (table de 16.3) ; l'image doit être en ligne à une adresse `https` publique de 256 caractères au plus, jamais un fichier local ; deux façons d'obtenir l'adresse (copier celle d'une image déjà en ligne, ou déposer la sienne dans un dépôt public) ; l'adresse est visible de qui voit la carte ; une faute dans un pack éteint la carte jusqu'à correction ; le badge ne paraît que si l'asset `logo` existe dans le Developer Portal.
- [ ] **Étape 2 : CLAUDE.md.** Structure à jour, et la règle : « Personnages : une URL de pack est publique et part sur Discord telle quelle ; ni nom de pack ni URL dans le journal ; aucune image dans le dépôt. »
- [ ] **Étape 3 : vérification complète**, puis commit `docs: personnages dans le README et CLAUDE.md`.
- [x] **Étape 4 : preuve en vrai, par Victor.** Arrêt : cette étape attend Victor, personne ne la joue à sa place. Il quitte l'app installée (« Quitter »), puis lance `DRC_LOG=DEBUG cargo run -- run` depuis la branche.
  1. « Personnage ▸ Ajouter un personnage… » : un nom, une adresse de GIF. L'image paraît sur sa carte Discord, la coche est sur le nouveau nom.
  2. À la main dans `config.toml` : ajouter `dort = "<autre adresse>"` au pack. Après le délai d'inactivité, l'image change.
  3. Clic sur la ligne déjà cochée : la coche reste. Clic sur « Aucun » : la carte revient au logo, sans badge.
  4. « Projets ▸ Ajouter un projet… » : le pack est toujours dans `config.toml`.
  5. Une faute dans le pack (clé `dor`) : la carte disparaît, le menu dit « config.toml invalide », le journal ne cite ni le nom ni l'adresse.
  6. Retirer à la main un pack (pas le pack actif) de `config.toml`, puis, avant 30 secondes, cliquer sa ligne dans le menu : rien n'est écrit, aucune alerte, la ligne disparaît.
  7. Ouvrir « Ajouter un personnage… », laisser le dialogue ouvert, cliquer un autre personnage : rien ne change, la coche reste sur le personnage de la config.
  Preuve faite par Victor le 2026-12-22 : les sept gestes passent. Dans ces gestes, « coche » désigne le ✓ du menu, pas le badge de la carte : ce badge reste absent tant que l'application Discord n'a pas d'asset `logo` (spec 16.2, point 7). Remarque relevée : le champ d'adresse du dialogue ne montre qu'une partie d'une adresse longue, qui est pourtant enregistrée en entier.

## Après les tâches

- Relecture de la branche entière (sécurité et cohérence), puis la spec 16 est alignée sur les écarts constatés à l'exécution.
- Lot suivant, design à part (spec 16.9) : personnage original en pixel art, hébergement, pack intégré au binaire.
