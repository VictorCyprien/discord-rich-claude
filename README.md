# discord-rich-claude

> Projet personnel non officiel, sans lien avec Anthropic ni Discord, ni approuvé par eux. Claude et Claude Code sont des marques d'Anthropic ; Discord est une marque de Discord Inc.

L'app de barre de menus s'appelle Clauderune (`~/Applications/Clauderune.app`) ; la commande reste `discord-rich-claude`.

Affiche sur ton profil Discord une carte « Joue à ClaudeCode » quand une session Claude Code tourne : activité en cours, modèle, tokens, durée. Le nom du projet n'apparaît que pour les dossiers que tu autorises.

Les hooks de Claude Code parlent au daemon par un socket Unix, le daemon parle à Discord par sa connexion locale. Le daemon n'ouvre aucune connexion réseau. Ce que montre la carte, adresse de l'image d'un personnage comprise, passe par Discord et devient visible de qui voit ton profil.

## Installation

Prérequis : macOS, la toolchain Rust (`cargo`, installé via [rustup](https://rustup.rs)) et Discord ouvert.

1. Crée l'application Discord : https://discord.com/developers/applications > New Application. Le Developer Portal refuse un nom avec une espace (erreur 50277, testé avec « Claude Code ») : utilise par exemple `ClaudeCode` ou `Claude·Code`. Le titre de la carte est le nom de l'application. Dans Rich Presence > Art Assets, dépose une image carrée sous la clé d'asset `logo`. Copie l'Application ID (General Information).
2. Compile, puis installe :

   ```bash
   cargo build --release
   ./target/release/discord-rich-claude install
   ```

   `install` refuse de tourner avec `sudo`. Il procède en 5 étapes :

   1. **Hooks Claude Code.** Il te montre la différence sur `~/.claude/settings.json` et attend un « o » explicite (Ctrl-C ou Ctrl-D = refus, rien n'est modifié). S'il relit le fichier et le trouve changé entre-temps, il n'écrit rien et affiche « settings.json non modifié : … » : relance simplement la commande. Il sauvegarde l'ancien fichier en `settings.json.bak-AAAAMMJJ-HHMMSS` (jamais écrasée) avant d'écrire le nouveau de façon atomique, en gardant les hooks des autres outils ; la sauvegarde et le fichier réécrit gardent tous les deux le mode (droits) de l'original.
   2. **Configuration.** Il crée `config.toml` s'il est absent (0600, liste blanche vide, Runa en personnage actif, jamais écrasé).
   3. **Application.** Il copie le binaire dans `~/Applications/Clauderune.app` (bundle minimal avec son icône, signé ad hoc, sans notarisation) et affiche « exécutable : … ». Si l'ancienne app `Discord Rich Claude.app` est présente, elle est retirée en dernier, une fois le LaunchAgent chargé et le lien posé (voir Migration).
   4. **LaunchAgent.** Il écrit et charge `~/Library/LaunchAgents/local.discord-rich-claude.plist`, qui lance le binaire du bundle à l'ouverture de ta session macOS, puis affiche « LaunchAgent chargé ».
   5. **Commande.** Il pose le lien `~/.local/bin/discord-rich-claude` vers le binaire du bundle. Il refuse, sans rien modifier, si une autre entrée occupe ce chemin. Un lien qui vise l'ancienne app est remplacé (« lien mis à jour »). Pour une migration depuis l'ancienne version Python, lance d'abord `uv tool uninstall discord-rich-claude`.

   Les sessions Claude Code déjà ouvertes prennent en compte les nouveaux hooks sans redémarrage (les hooks sont rechargés à chaud depuis les fichiers de settings).
3. `install` a créé `~/.config/discord-rich-claude/config.toml` s'il n'existait pas. Complètes-y `client_id` et `projets.autorises`. Dans le fichier créé par `install`, change seulement ces deux lignes, là où elles sont (`client_id` en tête, `autorises` sous `[projets]`) :

   ```toml
   client_id = "ton Application ID"
   autorises = ["/chemin/complet/vers/un/projet"]
   ```

   Garde le reste du fichier : dans une config créée par `install`, `personnage = "Runa"` et le bloc `[personnages."Runa"]` y sont déjà (voir [Personnages](#personnages)).

   La config est relue toute seule quand elle change. Sans `client_id`, le daemon journalise une seule erreur (« client_id absent : pas de connexion à Discord ») et n'affiche rien.

   `masquer_apres_min` (défaut 60 min) : la carte disparaît après une heure sans activité, plutôt que de rester coincée sur « Inactif » toute la nuit.

   Dans Discord, active Paramètres > Confidentialité de l'activité > « Partager mon activité ».

## Ce qui s'affiche

- Ligne 1 : l'activité (« Écrit du code », « Lance une commande », « Pilote 3 sous-agents », « Attend ta réponse », « Inactif »…), puis le nom du projet s'il est autorisé, sinon « Projet privé ».
- Ligne 2, en alternance toutes les `rotation_s` secondes : le modèle et les tokens de la session, puis le nombre de sessions et le cumul du jour.
- Le chrono part de l'ouverture de la plus ancienne session encore ouverte.
- Grande image : celle du [personnage](#personnages) actif selon l'humeur de Claude (Runa dans une config créée par `install`), avec `logo` en badge ; sans personnage : `logo`.

Les tokens comptés excluent les lectures du cache. Discord limite la mise à jour de la carte à une fois toutes les 15 s : l'activité peut avoir jusqu'à 15 s de retard.

## Confidentialité

- Refus par défaut : un projet absent de `projets.autorises` s'affiche « Projet privé ». La comparaison porte sur le chemin complet.
- Jamais affiché sur Discord : noms de fichiers, commandes, prompts, branche git, chemins.
- L'adresse de l'image d'un [personnage](#personnages) part sur Discord telle quelle, et qui voit la carte peut la lire : n'y mets ni jeton ni nom privé.
- Le daemon ne garde qu'une liste fermée de champs de chaque hook : `session_id`, `cwd`, `hook_event_name`, `tool_name`, `agent_id`, `transcript_path`, et l'en-tête `X-Claude-Pid`. Le reste (texte des prompts, `tool_input`, `last_assistant_message`…) est jeté à la réception et jamais écrit dans le log.

## Barre de menus

Le daemon vit dans la barre de menus macOS : une icône, sans présence dans le Dock. Trois états :

| État | Effet |
|---|---|
| Allumé | Les hooks sont suivis, la carte est affichée (Discord se connecte quand une session compte). |
| En pause | Les hooks sont suivis et les sessions restent à jour, mais la carte est effacée. La connexion à Discord est gardée si elle est déjà ouverte. Au retour à « Allumé », la carte courante est renvoyée aussitôt (dans la limite de 15 s). |
| Arrêté | La connexion à Discord est fermée, les hooks sont répondus `204` et ignorés, rien n'est gardé. Au retour à « Allumé », l'état se reconstruit au fil de l'eau. |

Le menu compte une ligne d'état grisée (« Allumé », « En pause » ou « Arrêté »), puis « Allumer », « Mettre en pause », « Arrêter », un séparateur et « Quitter ». Les sous-menus « Projets » et « Personnage » (voir plus bas) se placent après « Arrêter », entre deux séparateurs, avant « Quitter ». « Projets » n'affiche jamais de session ni de projet hors de la liste blanche.

- L'état est toujours « Allumé » au lancement, donc à l'ouverture de session : aucun état n'est mémorisé sur disque.
- « Quitter » ferme le daemon et ne relance rien. Pour le relancer, ouvre l'app « Clauderune » (Spotlight, Launchpad) : sans argument, le binaire fait `run`.
- Un crash n'est pas relancé : le plist n'a pas de `KeepAlive`. Le daemon arrêté ne gêne jamais Claude Code (voir Dépannage).

## Projets

Le sous-menu « Projets » montre les projets de la liste blanche, triés par nom affiché. Chaque projet a un sous-menu : son chemin (grisé), « Renommer… », « Changer le dossier… » et « Retirer… ». « Ajouter un projet… » choisit un dossier puis demande le nom à afficher sur Discord. Les dialogues passent par `osascript`. Le menu réécrit `config.toml` (0600, de façon atomique) ; il refuse si le fichier est invalide ou est un lien symbolique, et refuse `/` ou le dossier personnel comme projet. Attention : la réécriture par le menu efface les commentaires personnels et les clés inconnues de `config.toml` (copie-le avant si tu y tiens).

Un projet peut porter un alias, affiché sur Discord à la place du nom de son dossier, y compris pour ses sous-dossiers et ses worktrees :

```toml
[projets]
autorises = ["~/Workspace/Perso/discord-rich-claude"]

[projets.alias]
"~/Workspace/Perso/discord-rich-claude" = "DiscordRichClaude"
```

La clé doit désigner un chemin de `autorises` (comparé après résolution) ; sinon la config est invalide et rien n'est affiché. Un alias fait de 1 à 32 caractères, sans espace au début ni à la fin, sans caractère de contrôle.

## Personnages

Un personnage remplace la grande image de la carte par une image, animée (GIF) ou fixe, qui change avec ce que fait Claude. Runa, une mage en pixel art, est livrée avec l'app ; tu peux ajouter les tiens. Sans personnage, la grande image reste `logo`.

```toml
personnage = "Chara"

[personnages.Chara]
defaut = "https://exemple.org/chara.gif"
pilote = "https://exemple.org/chara-pilote.gif"
dort   = "https://exemple.org/chara-dort.gif"
```

`personnage` est une clé de tête : place-la avant `[projets]`. Elle nomme le pack actif exactement, majuscules comprises ; absente ou vide, il n'y a pas de personnage.

Il y a cinq humeurs, déduites de l'activité affichée :

| Clé | Activités |
|---|---|
| `reflechit` | « Réfléchit », « Lit le code », « Cherche sur le web » |
| `construit` | « Écrit du code », « Lance une commande », « Travaille » |
| `pilote` | « Pilote des sous-agents », « Pilote 1 sous-agent », « Pilote N sous-agents » |
| `attend` | « Attend ta réponse », « Attend ta validation » |
| `dort` | « Inactif » |

Un pack a au moins une clé parmi ces cinq et `defaut`. Une humeur sans image prend `defaut` ; sans `defaut`, la carte est celle sans personnage. Toute autre clé dans un pack rend la config invalide.

Le nom d'un pack fait de 1 à 32 caractères, sans caractère de contrôle, sans espace au début ni à la fin. S'il contient une espace, un point, un accent ou un autre caractère spécial, mets-le entre guillemets dans le fichier : `[personnages."Mon perso"]`.

L'image doit être en ligne, à une adresse publique : `https://` suivi d'une lettre ou d'un chiffre, sans `@` avant le premier `/`, `?` ou `#` (donc sans identifiant dans l'adresse), 256 caractères au plus, sans espace ni accent. Ce n'est jamais un fichier local : ce sont les serveurs de Discord qui la chargent. Pour obtenir cette adresse, copie celle d'une image déjà en ligne, ou dépose la tienne dans un dépôt public et copie l'adresse directe du fichier (sur GitHub, celle en `raw.githubusercontent.com`). Elle est visible de qui voit la carte. Une adresse morte donne une image cassée, et le daemon ne peut pas le savoir.

Le sous-menu « Personnage » coche le personnage actif. Cliquer un nom le choisit, « Aucun » revient à la carte sans personnage. « Ajouter un personnage… » demande « Nom du personnage : » puis « Adresse de l'image (https://…) : », crée un pack avec la seule clé `defaut` et l'active. Le nom `Runa` est pris par le personnage livré : il est refusé (« Ce personnage existe déjà. »). Les images des autres humeurs, le renommage et le retrait d'un personnage se font à la main dans `config.toml`. Comme pour les projets, une écriture par le menu efface tes commentaires et les clés inconnues ; les packs sont gardés.

Une faute dans un pack, même inactif, ou un `personnage` qui ne nomme aucun pack rend la config invalide : la carte disparaît jusqu'à correction, et le menu dit « config.toml invalide ».

**Runa.** Une config créée par `install` l'a pour personnage actif. `install` ne modifie pas une config qui existait déjà : clique « Runa » dans le sous-menu « Personnage », qui écrit son pack dans `config.toml` et l'active. Si ton fichier a déjà un pack nommé exactement `Runa`, c'est lui qui sert. Tant que `config.toml` est valide et n'est pas un lien symbolique, la ligne « Runa » reste dans le sous-menu, même sans son bloc dans le fichier. Pour t'en passer, choisis « Aucun » : son bloc reste dans le fichier.

Ses images viennent du dépôt public [`pixel-gifs`](https://github.com/VictorCyprien/pixel-gifs), sous licence CC BY 4.0. Leurs adresses visent un tag (`runa-v1`), qui n'est jamais déplacé : l'image derrière une adresse ne change pas. Comme Runa est active dans une config neuve, qui voit ta carte peut lire ces adresses, donc le nom du compte et du dépôt GitHub qui hébergent les images. Une image corrigée sortira sous un nouveau tag, avec une nouvelle version de l'app, mais ta config garde ses adresses. Pour passer aux nouvelles images après la mise à jour de l'app, dans cet ordre :

1. choisis « Aucun » ;
2. retire à la main le bloc `[personnages."Runa"]` de `config.toml` ;
3. clique « Runa ».

L'ordre compte : `personnage = "Runa"` sans son bloc rend la config invalide.

Le badge `logo` ne paraît que si un asset nommé `logo` existe dans ton application Discord (Developer Portal, voir [Installation](#installation)). Sinon Discord l'ignore sans erreur.

## Migration

Avant Clauderune, l'app s'appelait `Discord Rich Claude.app`. Choisis « Quitter » dans le menu de l'app avant `install`, qui refuse si l'app tourne. `install` retire l'ancienne app en dernier, après avoir chargé le LaunchAgent et posé le lien (`ancienne app retirée : …`) et met à jour le lien `~/.local/bin/discord-rich-claude` s'il visait l'ancien binaire. Si l'ancienne app ne peut pas être retirée, `install` le signale (`ancienne app laissée en place : …`) et continue.

## Commandes

| Commande | Effet |
|---|---|
| `discord-rich-claude run` | Lance le daemon et l'icône de la barre de menus au premier plan (ouvrir l'app fait la même chose) |
| `discord-rich-claude install` | Hooks, config, app, LaunchAgent, lien de commande (relançable sans risque) |
| `discord-rich-claude uninstall` | Retire nos hooks, le LaunchAgent, l'app et le lien de commande ; garde la config |
| `discord-rich-claude status` | Daemon joignable, Discord connecté, nombre de sessions, état (Allumé, En pause, Arrêté) |

Il n'y a ni `pause` ni `resume` en ligne de commande : seul le menu change l'état.

## Mise à jour

Choisis d'abord « Quitter » dans le menu de l'app : `install` refuse si l'app tourne.

```bash
cargo build --release
./target/release/discord-rich-claude install
```

`install` remplace le binaire du bundle, puis décharge et recharge le LaunchAgent : le daemon repart alors avec la nouvelle version.

## Désinstallation

```bash
discord-rich-claude uninstall
```

Même confirmation « o » que `install` pour `settings.json`. Elle retire nos hooks, le LaunchAgent, `~/Applications/Clauderune.app` (et `Discord Rich Claude.app` si elle traîne encore) et le lien `~/.local/bin/discord-rich-claude` (seulement s'il pointe vers le binaire du bundle, ancien ou nouveau ; sinon il est laissé en place). Elle garde la config, les sauvegardes de `settings.json`, les logs et le dossier d'état.

## Dépannage

- Log : `~/Library/Logs/discord-rich-claude/daemon.log` (tourne automatiquement). Plus de détail : quitte d'abord le daemon par le menu (« Quitter »), puis lance `DRC_LOG=DEBUG discord-rich-claude run`. Le LaunchAgent écrit aussi `launchd.out.log` et `launchd.err.log` dans le même dossier. Pour revenir au lancement normal, quitte ce `run` (Ctrl-C) puis ouvre l'app « Clauderune ».
- `discord-rich-claude run` lancé à la main pendant que le daemon tourne déjà affiche « un daemon tourne déjà sur … » et s'arrête : c'est attendu, le daemon occupe déjà le socket.
- Pas de carte : vérifie `client_id`, que `config.toml` est valide (sinon elle est ignorée en entier, et le log dit « config invalide » ou « config illisible »), que Discord desktop tourne, l'état dans la barre de menus (« En pause » ou « Arrêté » n'affichent rien) et Paramètres Discord > Confidentialité de l'activité > « Partager mon activité ». `discord-rich-claude status` résume l'essentiel.
- Le daemon arrêté ne gêne jamais Claude Code : les hooks échouent sans bruit.

## Développement

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
DRC_LOG=DEBUG cargo run -- run
```

Conventions de code et de test : voir `CLAUDE.md`.

Spec : `docs/superpowers/specs/2026-09-18-discord-rich-claude-design.md`.

## Licence

MIT, voir [`LICENSE`](LICENSE).
