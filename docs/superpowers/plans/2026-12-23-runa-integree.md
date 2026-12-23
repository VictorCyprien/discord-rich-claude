# Runa livrée avec l'app : plan d'implémentation

> **Pour les agents :** SOUS-SKILL REQUIS : superpowers:subagent-driven-development (recommandé) ou superpowers:executing-plans, tâche par tâche. Les étapes sont des cases à cocher (`- [ ]`).

**But :** une config créée par `install` a Runa pour personnage actif, et le menu « Personnage » propose toujours « Runa ».

**Architecture :** le binaire porte un modèle de pack (un nom, cinq adresses taguées). `install` et le clic « Runa » le recopient dans `config.toml`. La lecture de la config, `sessions`, `carte` et `presence` ne changent pas : le fichier reste la seule vérité.

**Technique :** Rust, crate unique, aucune crate ajoutée. Tests unitaires dans chaque module (`cargo test`).

**Spec :** `docs/superpowers/specs/2026-09-18-discord-rich-claude-design.md`, section 18 (et 16.4, 16.6, 16.7 qu'elle complète).

## Contraintes globales

- Tout en français : code, tests, commentaires, commits. Rien à traduire.
- Aucune crate ajoutée, aucun accès réseau, aucune image dans le dépôt.
- Libellés codés en dur, ceux de la spec : « Ce personnage existe déjà. », « personnage changé depuis le menu », « config.toml est invalide : corrige-la avant de changer de personnage. ». Aucun libellé nouveau.
- Le journal ne cite ni nom de pack ni adresse, Runa comprise.
- Les tests ne touchent aucun vrai chemin utilisateur (`tempfile`), ne lancent pas le vrai `osascript`.
- Noms des tests : un test porté depuis pytest garde `test_<nom pytest>` ; un test nouveau n'a pas de préfixe `test_`.
- Les tests citent les adresses du modèle par `pack_livre()` ou par le texte de 18.4 ; ailleurs, les URL restent factices (`https://exemple.org/…`).
- Adresses du modèle, exactes : `https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/<humeur>.gif`, `<humeur>` = `Humeur::cle()`.
- Vérification de fin de tâche : `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- Commits : message en français, terminé par les deux lignes d'attribution de la session.
- Branche : `feature/runa-integree`. Jamais de push.

## Points de relecture

Entrées que la spec implique et qui mordraient un utilisateur. Chacune a son test dans la tâche qui porte le code.

1. Le fichier a déjà un bloc `[personnages.Runa]` qui diffère du modèle (écrit à la main, ou par une ancienne version) : un clic « Runa » le choisit sans le remplacer. Tâche 2.
2. `personnage = "Runa"` alors que le bloc a été retiré à la main : la config reste invalide, le clic alerte et n'écrit rien (pas de réparation silencieuse). Tâche 2.
3. Le fichier a un pack `runa` (autre casse) : deux lignes, « Runa » puis « runa » ; le nom `runa` reste libre pour un ajout. Tâche 2.
4. Config neuve puis première écriture par le menu : le texte ne bouge pas, le bloc et la clé restent. Tâche 1.
5. Config existante sans Runa, puis édition de projet : aucun bloc Runa n'apparaît. Tâche 2 (tests existants `rendu_sans_personnage_inchange` et `edition_de_projet_garde_les_packs`, à garder verts sans les modifier).

---

### Tâche 1 : le modèle et la config neuve

**Fichiers :**
- Modifier : `src/config.rs` (constantes après `Pack`, `CONFIG_PAR_DEFAUT`, tests)
- Modifier : `src/projets.rs` (tests seulement)

**Interfaces :**
- Consomme : `Pack`, `Humeur::TOUTES`, `Humeur::cle()`, `url_valide`, `valider`, `ConfigEditable::lire`, `ConfigEditable::rendre`.
- Produit, dans `config` :
  - `pub const NOM_PACK_LIVRE: &str = "Runa";`
  - `pub fn pack_livre() -> Pack` : cinq humeurs, `defaut: None`, adresse = base + `humeur.cle()` + `.gif`.
  - `pub const CONFIG_PAR_DEFAUT: &str` : le texte de la spec 18.4, à l'octet près.

- [x] **Étape 1 : écrire les tests rouges dans `src/config.rs`**

```rust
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
    let attendu = Config {
        personnage: Some(NOM_PACK_LIVRE.to_string()),
        personnages: BTreeMap::from([(NOM_PACK_LIVRE.to_string(), pack_livre())]),
        ..Config::default()
    };
    assert_eq!(c, attendu);
    for h in Humeur::TOUTES {
        assert_eq!(c.image_personnage(h), pack_livre().image(h));
    }
}
```

Modifier deux tests existants :

- `config_par_defaut_texte_exact` : le texte attendu devient celui de la spec 18.4 (lignes de tête, `personnage = "Runa"` après `rotation_s = 20`, `[projets]`, puis `[personnages."Runa"]` et ses cinq lignes dans l'ordre `reflechit`, `construit`, `pilote`, `attend`, `dort`, une ligne vide avant chaque table, fin par `\n`). Le commentaire « du Python » disparaît.
- `test_config_par_defaut_creee_et_refuse_tout` (nom gardé) : `charger(&f)` vaut le même `attendu` que `config_neuve_runa_active` (aucun projet, pas de `client_id`, Runa active).

- [x] **Étape 2 : écrire les tests rouges dans `src/projets.rs`**

Remplacer `config_absente_rendue_a_l_octet_pres` par :

```rust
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
```

- [x] **Étape 3 : lancer, voir échouer**

Lancer : `cargo test --lib -- config:: projets::`
Attendu : erreur de compilation (`pack_livre`, `NOM_PACK_LIVRE` inconnus).

- [x] **Étape 4 : implémenter dans `src/config.rs`**

`NOM_PACK_LIVRE`, une constante privée pour la base des adresses, `pack_livre()`, et le nouveau texte de `CONFIG_PAR_DEFAUT`. Le texte de la config neuve reste un texte fixe (`concat!`) ; les tests de l'étape 1 et 2 le lient au modèle. Commentaire de doc sur le modèle : il ne sert qu'à écrire dans `config.toml`, jamais à bâtir la carte (spec 18.3).

- [x] **Étape 5 : lancer, voir passer**

Lancer : `cargo test`, puis `cargo clippy --all-targets -- -D warnings`, puis `cargo fmt --check`.
Attendu : tout vert, aucun avertissement.

- [x] **Étape 6 : commit**

```bash
git add src/config.rs src/projets.rs
git commit -m "feat: modèle du pack Runa et config neuve avec Runa active"
```

---

### Tâche 2 : la ligne « Runa » du menu

**Fichiers :**
- Modifier : `src/projets.rs` (`personnages`, `nom_personnage_libre`, `choisir_personnage`, tests)
- Modifier : `src/menu.rs` (tests seulement)
- Modifier : `src/edition.rs` (tests seulement)

**Interfaces :**
- Consomme (tâche 1) : `config::NOM_PACK_LIVRE`, `config::pack_livre()`, `config::CONFIG_PAR_DEFAUT`.
- Produit, signatures inchangées dans `ConfigEditable` :
  - `personnages(&self) -> Vec<String>` : les noms du fichier, plus `NOM_PACK_LIVRE` s'il n'y est pas. Tri : sans tenir compte de la casse, puis par nom exact (`Runa` avant `runa`), quel que soit celui des deux qui vient du fichier.
  - `nom_personnage_libre(&self, saisi) -> Result<String, ErreurEdition>` : `NOM_PACK_LIVRE` (comparaison exacte, après rognage) rend `PersonnageExistant`, que le pack soit dans le fichier ou non.
  - `choisir_personnage(&mut self, nom) -> Result<bool, ErreurEdition>` : `Some(NOM_PACK_LIVRE)` sans pack de ce nom dans le fichier insère `pack_livre()` puis le choisit (`Ok(true)`). Tout le reste comme aujourd'hui : un autre nom absent rend `PersonnageAbsent`, le pack du fichier n'est jamais remplacé.
- `edition.rs` et `menu.rs` : aucun changement de code. `lignes_personnages` passe par `personnages()`, `editer` par `choisir_personnage` et `nom_personnage_libre`.

- [x] **Étape 1 : écrire les tests rouges dans `src/projets.rs`**

```rust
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
```

- [x] **Étape 2 : écrire les tests rouges dans `src/menu.rs`**

Modifier trois tests existants (la liste gagne « Runa ») :

- `lignes_personnages_triees_et_actif` : `liste(&["Abel", "Runa", "zoe"], Some("zoe"))`.
- `lignes_personnages_sans_pack` : les deux assertions (fichier sans pack, fichier absent) attendent `liste(&["Runa"], None)`.
- `clic_sans_ecriture_garde_l_actif` : `liste(&["Abel", "Runa", "zoe"], Some("zoe"))`.

Ajouter :

```rust
#[test]
fn lignes_personnages_pack_livre_du_fichier_une_seule_ligne() {
    let (_dossier, config) = config_avec(
        "personnage = \"Runa\"\n[personnages.Runa]\ndefaut = \"https://exemple.org/r.gif\"\n",
    );
    assert_eq!(
        lignes_personnages(&config, None),
        liste(&["Runa"], Some("Runa"))
    );
}

#[test]
fn lignes_personnages_cle_sans_bloc_invalide() {
    let (_dossier, config) = config_avec("personnage = \"Runa\"\n");
    assert_eq!(
        lignes_personnages(&config, None),
        LignesPersonnages::Invalide
    );
}
```

- [x] **Étape 3 : écrire les tests rouges dans `src/edition.rs`**

```rust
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
        assert!(texte.contains(&format!("{} = \"{url}\"\n", h.cle())), "{texte}");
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
```

- [x] **Étape 4 : lancer, voir échouer**

Lancer : `cargo test --lib -- projets:: menu:: edition::`
Attendu : les tests nouveaux et modifiés échouent (liste sans « Runa », `PersonnageAbsent` au clic, nom `Runa` accepté). `cle_du_pack_livre_sans_bloc_reste_invalide` et `lignes_personnages_cle_sans_bloc_invalide` peuvent déjà passer : ils fixent un comportement à garder.

- [x] **Étape 5 : implémenter dans `src/projets.rs`**

Les trois fonctions de la rubrique « Interfaces ». Mettre à jour leurs commentaires de doc (spec 18.5). Rien d'autre ne change : ni `lire`, ni `rendre`, ni `ecrire`, ni `relecture_fidele`.

- [x] **Étape 6 : lancer, voir passer**

Lancer : `cargo test`, puis `cargo clippy --all-targets -- -D warnings`, puis `cargo fmt --check`.
Attendu : tout vert. `rendu_sans_personnage_inchange` et `edition_de_projet_garde_les_packs` passent sans avoir été modifiés.

- [x] **Étape 7 : commit**

```bash
git add src/projets.rs src/menu.rs src/edition.rs
git commit -m "feat: ligne Runa toujours proposée dans le menu Personnage"
```

---

### Tâche 3 : documentation

**Fichiers :**
- Modifier : `README.md` (section « Personnages », et la ligne « Grande image » de la section sur la carte si elle dit qu'aucun personnage n'est fourni)
- Modifier : `CLAUDE.md` (règle « Personnages »)

**Interfaces :** aucune.

- [x] **Étape 1 : README, section « Personnages »**

Ton et personne du reste du README (tutoiement). À écrire :

- La phrase « Aucun n'est fourni avec l'app : tu ajoutes les tiens. » devient : Runa, une mage en pixel art, est livrée avec l'app ; tu peux ajouter les tiens.
- Un paragraphe « Runa » : une config créée par `install` l'a pour personnage actif ; une config plus ancienne ne change pas, la ligne « Runa » du menu écrit son pack dans `config.toml` et l'active ; si le fichier a déjà un pack nommé `Runa`, c'est lui qui sert.
- Ses images : dépôt public `https://github.com/VictorCyprien/pixel-gifs`, sous CC BY 4.0 ; adresses figées par tag (`runa-v1`).
- Suivre un nouveau modèle après une mise à jour de l'app, dans cet ordre : choisir « Aucun », retirer le bloc `[personnages."Runa"]` à la main, cliquer « Runa ». Dire pourquoi l'ordre compte : `personnage = "Runa"` sans le bloc rend la config invalide.
- S'en passer : « Aucun ».
- Dans le paragraphe du sous-menu : le nom `Runa` n'est pas libre pour « Ajouter un personnage… » (« Ce personnage existe déjà. »).

L'exemple `Chara`, le tableau des humeurs et les règles d'adresse ne changent pas.

- [x] **Étape 2 : `CLAUDE.md`, règle « Personnages »**

Ajouter à la fin de la ligne : le pack livré (`config::pack_livre`) ne porte que des adresses taguées, et ne sert qu'à écrire `config.toml`.

- [x] **Étape 3 : vérifier**

Lancer : `grep -n "Aucun n'est fourni" README.md` (attendu : rien) et `cargo test` (attendu : vert, rien n'a changé dans le code).

- [x] **Étape 4 : commit**

```bash
git add README.md CLAUDE.md
git commit -m "docs: Runa livrée avec l'app, README et règle des personnages"
```

---

## Après les tâches

- Relecture finale de la branche (sécurité et cohérence, modèle `opus`), une vague de corrections au plus.
- Preuve en vrai, par Victor (spec 18.9) : choisir « Aucun », retirer son bloc `Runa` à la main, voir la ligne « Runa », la cliquer, retrouver le bloc et l'image sur Discord. En option : config de côté, `install`, lecture de la config créée, remise en place. La confirmation d'`install` revient à Victor.
- La spec 18 est alignée sur le code, puis la branche est proposée à la fusion dans `develop`.

## Exécution (2026-12-23)

Les trois tâches sont faites, en sous-agents, chacune relue. Commits : `4ebf1b5` (tâche 1), `35172b7` (tâche 2), `0df7bcd` et `6153fa0` (tâche 3), `af60d12` et `b94a210` (vague de corrections après la relecture finale).

Écarts au plan :

- Tâche 2 : quatre tests existants que le plan ne nommait pas attendaient une liste sans « Runa » (`ajouter_personnage_cas`, `aller_retour_nom_a_caracteres_speciaux`, `personnages_tries_sans_casse`, `ajout_garde_une_modification_concurrente`). Seule leur attente a changé.
- Tâche 3 : l'étape 3 de l'installation du README, que le plan ne citait pas, montrait un exemple de config sans Runa. Elle dit maintenant de changer deux lignes dans le fichier créé, sans l'écraser.
- Relecture finale (sécurité et cohérence) : aucun défaut de comportement. Une vague de corrections, surtout de documentation : README (« Ce qui s'affiche », adresse visible, phrase sur le tag), spec 18 (quatre précisions, en-tête), et dans le code une condition morte de `menu.rs` retirée (le plan disait « aucun changement de code » dans ce fichier) et trois commentaires.
- Après la re-relecture, trois phrases précisées à la main par le contrôleur (README : lien symbolique ; spec 18.1 et 18.5).

Laissé exprès :

- Le test `choisir_le_pack_livre_absent_ecrit_le_modele` cherche les lignes d'adresse dans tout le texte ; l'égalité exacte du pack est prouvée dans `projets`.
- Les adresses gardent la forme courte (`…/runa-v1/…`) ; la forme `refs/tags/` est à étudier pour `runa-v2` (spec 18.3).
- La protection des tags `runa-v*` sur le dépôt d'images reste à poser par Victor.

Contrôles sur la tête de la branche : `cargo test` 453 passés, 0 échec, 5 ignorés ; `cargo clippy --all-targets -- -D warnings` et `cargo fmt --check` propres.

Preuve en vrai faite par Victor le 2026-12-23 (spec 18.9), config neuve comprise.
