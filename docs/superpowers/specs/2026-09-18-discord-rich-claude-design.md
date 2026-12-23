# Discord Rich Presence pour Claude Code — design

Date : 2026-09-18 · Statut : validé en brainstorming, en attente de relecture

Amendement du 2026-11-20 (section 14) : réécriture en Rust et widget de barre de menus. Là où une section 2 à 13 contredit la section 14, la section 14 l'emporte.

Amendement du 2026-11-21 (section 15) : projets dans le menu, alias, Clauderune. Là où elle diverge des sections précédentes, la section 15 l'emporte.

Amendement du 2026-12-22 (section 16) : personnages, image de la carte selon l'humeur. Là où elle diverge des sections précédentes, la section 16 l'emporte. Section 16 validée par Victor le 2026-12-22. La section 16 a été alignée sur le code après exécution du plan, le 2026-12-22.

Amendement du 2026-12-22 (section 17) : personnage original, Runa et son dépôt d'images. Là où elle diverge des sections précédentes, la section 17 l'emporte. Section 17 validée par Victor le 2026-12-22.

Amendement du 2026-12-23 (section 18) : Runa livrée avec l'app. Là où elle diverge des sections précédentes, la section 18 l'emporte. Section 18 validée par Victor le 2026-12-23.

## 1. Objectif

Quand une session Claude Code tourne sur la machine, le profil Discord affiche une carte « Joue à ClaudeCode » avec l'activité en cours, le modèle, les tokens et la durée. Le nom du projet n'apparaît que pour les projets explicitement autorisés.

Usage personnel, macOS, Discord desktop installé.

## 2. Décisions

| Sujet | Décision | Raison |
|---|---|---|
| Réutiliser un projet existant | Non, on code le nôtre | 5 projets évalués (rar-file/claude-rpc, BrunoJurkovic/claude-code-discord-status, tsanva et Jerit3787/cc-discord-presence, StealthyLabsHQ/claude-rpc) : aucun n'a de liste blanche de projets. Le plus proche (rar-file) a une liste noire et envoie des statistiques à un serveur tiers par défaut. |
| Architecture | Hooks Claude Code + daemon local | Un hook seul ne peut pas tenir la carte : Discord l'efface quand la connexion IPC se ferme. Les hooks donnent un état exact et immédiat. |
| Langage | Python 3.13, uv, asyncio, pypresence (remplacé par Rust, voir 14.1) | Stack maîtrisée, relisible. Go aurait un binaire unique et moins de RAM, gain négligeable en usage perso. |
| Transport hook → daemon | `curl` sur socket Unix, hooks **synchrones** | Garantit l'ordre des événements (un `Stop` ne peut pas arriver avant le dernier `PreToolUse`). Coût attendu ~10 ms par événement, à mesurer en L1. |
| Nom du projet | Liste blanche, refusé par défaut | Aucun nom de projet client ne peut sortir par erreur. |
| Plusieurs sessions | La carte suit la session la plus récemment active, avec un compteur | |
| Tokens | Sans les lectures du cache | Les lectures du cache (94 % du total mesuré sur une session réelle) grossissent avec la longueur du contexte, pas avec le travail fait. |
| Demande de permission | `PermissionRequest`, pas `Notification` | Plus précis. `notification_type` sort donc de la liste des champs lus. |

## 3. Architecture

```
Claude Code ──hook synchrone: curl --unix-socket──▶ daemon Python ──IPC──▶ Discord
                                                      │
                                           lit les transcripts JSONL
                                           (tokens, modèle)
```

Modules du daemon, chacun testable seul :

| Module | Rôle | Dépendances |
|---|---|---|
| `serveur` | Reçoit les événements sur le socket Unix, filtre les champs, les passe à `sessions` | asyncio (stdlib) |
| `sessions` | État en mémoire de chaque session. Logique pure, aucune entrée-sortie | aucune |
| `tokens` | Lecture incrémentale des transcripts : tokens par session, cumul du jour, modèle | aucune |
| `carte` | Fonction pure : état + config + instant → carte Discord (ou « rien ») | aucune |
| `discord` | Connexion pypresence, reconnexion, envoi regroupé, effacement | pypresence |
| `config` | Lecture et rechargement du TOML | tomllib (stdlib) |
| `installation` | `install` / `uninstall` : hooks dans settings.json, LaunchAgent | stdlib |

Le serveur HTTP est codé à la main sur `asyncio.start_unix_server` (deux routes : `POST /event`, réponse `204` ; `GET /etat`, réponse `200` avec `{"discord": bool, "sessions": int}` pour la commande `status`), sans aiohttp : c'est petit. Corps limité à 16 Mo : un `PreToolUse` sur `Write` transporte tout le contenu du fichier.

Une boucle de contrôle tourne toutes les 30 s : inactivité, sessions mortes, relecture des transcripts, rechargement de la config, rotation de la ligne 2.

## 4. Événements et état

### 4.1 Hooks écoutés

| Hook | Effet sur la session |
|---|---|
| `SessionStart` | Crée la session : dossier, heure de début, transcript |
| `UserPromptSubmit` | Activité du fil principal = « Réfléchit » |
| `PreToolUse` | Activité du fil principal = libellé de l'outil (4.2) |
| `PermissionRequest` | « Attend ta validation » |
| `Stop` | « Attend ta réponse » |
| `SubagentStart` | Ajoute `agent_id` à la liste des sous-agents en cours |
| `SubagentStop` | Retire `agent_id` de la liste |
| `SessionEnd` | Supprime la session |

Tout événement, quel qu'il soit, met à jour l'heure du dernier événement de la session. Une session inconnue est créée au premier événement reçu, pas seulement à `SessionStart` : après un redémarrage du daemon, l'état se reconstruit au fil de l'eau.

Un événement qui porte un `agent_id` vient d'un sous-agent : il compte comme activité mais ne change pas l'activité du fil principal.

### 4.2 Libellés d'outil

Jamais de nom de fichier ni de commande, seulement une catégorie :

```
Edit, Write, NotebookEdit  → « Écrit du code »
Bash                       → « Lance une commande »
Read, Grep, Glob           → « Lit le code »
WebSearch, WebFetch        → « Cherche sur le web »
Agent                      → « Pilote des sous-agents »
tout autre outil, MCP      → « Travaille »
```

### 4.3 Activité affichée d'une session

Par ordre de priorité :

1. Aucun événement (fil principal ou sous-agent) depuis `inactif_apres_min` → « Inactif ».
2. Liste des sous-agents non vide → « Pilote N sous-agents » (« Pilote 1 sous-agent » au singulier).
3. Sinon, l'activité du fil principal.

Quand la liste des sous-agents se vide, la carte revient à l'activité du fil principal, par exemple « Attend ta réponse » si `Stop` est arrivé entre-temps.

### 4.4 Boucle de contrôle (30 s)

- Un sous-agent sans aucun événement depuis `inactif_apres_min` est retiré de la liste (`SubagentStop` perdu).
- Une session dont le processus Claude n'existe plus est supprimée (terminal tué, crash, `SessionEnd` perdu). Le hook envoie le PID du processus Claude dans l'en-tête `X-Claude-Pid: $PPID` ; le daemon teste `os.kill(pid, 0)`.
- Sans PID valide pour une session, pas de purge par PID. Si L1 montre que `$PPID` n'est pas le processus Claude, repli : purge d'une session sans événement depuis 12 h.

### 4.5 Plusieurs sessions

- Session affichée : celle dont le dernier événement est le plus récent.
- Compteur : nombre de sessions vivantes qui comptent pour la carte (voir « Masquage » ci-dessous).
- Tokens de la session : ceux de la session affichée.
- Cumul du jour : toutes les sessions, depuis minuit heure locale.
- Zéro session vivante : la carte est effacée et la connexion à Discord fermée.

## 5. La carte

```
JOUE À
ClaudeCode
[logo]  Écrit du code · DiscordRichClaude       ← details
        Opus 5 · 445 k tokens                    ← state, vue A
        01:23:45 écoulé                          ← timestamps.start

  toutes les rotation_s secondes, state passe à la vue B :

        3 sessions · 8,4 M aujourd'hui           ← state, vue B
```

- Titre : nom de l'application Discord créée par Victor sur le Developer Portal. Le Portal refuse un nom avec une espace (erreur 50277, testé avec « Claude Code ») : le nom réel est `ClaudeCode` ou `Claude·Code`. Logo : image de l'application, clé d'asset `logo`.
- `details` : activité (4.3), puis ` · <projet>` si le dossier est autorisé, sinon ` · Projet privé`.
- `state`, vue A : `<modèle> · <tokens session> tokens`.
- `state`, vue B : `<N> session(s) · <cumul du jour> aujourd'hui`.
- Chrono : heure de début de la plus ancienne session qui compte pour la carte. Il ne saute pas quand la carte change de session. Après un redémarrage du daemon, le début d'une session reconstruite est l'heure du premier événement reçu.
- Libellés en français, codés en dur.
- Formats de nombre : `< 1 000` tel quel (`850`), `< 1 000 000` en milliers (`445 k`), au-delà en millions avec une décimale et virgule (`1,2 M`).
- Nom du modèle : `claude-(opus|sonnet|haiku|fable)-X[-Y][-AAAAMMJJ]` → `<Famille> X` ou `<Famille> X.Y` (`claude-opus-5` → `Opus 5`, `claude-haiku-4-5-20251001` → `Haiku 4.5`). Identifiant inconnu : affiché sans le préfixe `claude-`. Modèle absent : vue A sans modèle.

Envoi à Discord : seulement si la carte a changé, et pas plus d'une fois par intervalle minimal. La valeur de cet intervalle dépend de la limite de fréquence de Discord, vérifiée en L1 ; les mises à jour d'une rafale sont regroupées, la dernière gagne.

Masquage : une session sans aucun événement (fil principal ou sous-agent) depuis `masquer_apres_min` (défaut 60) ne compte plus pour la carte : ni affichée, ni comptée, ni dans le chrono. Elle reste suivie tant que son processus vit et recompte au premier événement. Quand aucune session ne compte, la carte est effacée. Décision de Victor, 2026-09-18.

## 6. Tokens et modèle

- Tokens comptés : `input_tokens + cache_creation_input_tokens + output_tokens`. `cache_read_input_tokens` est exclu.
- Fichiers d'une session : son transcript (`transcript_path`) et `<dossier du transcript>/<session_id>/subagents/*.jsonl`.
- Dédoublonnage : une entrée par couple `(message.id, requestId)` à l'échelle de chaque agrégat (session, jour), y compris entre fichiers différents, en gardant pour chaque champ la valeur maximale. Mesuré sur une session réelle : 100 entrées de sous-agents répétées avec des valeurs différentes. Garder la première occurrence sous-compte.
- Lecture incrémentale : un décalage en octets par fichier, seules les lignes complètes sont lues ; une ligne incomplète en fin de fichier attend le tour suivant. Ligne illisible : ignorée et notée dans le log.
- Cumul du jour : entrées dont le `timestamp` (UTC dans les transcripts) tombe après minuit heure locale, dans tous les `~/.claude/projects/**/*.jsonl` modifiés depuis minuit. Recalculé au démarrage du daemon depuis les transcripts : aucun fichier d'état propre. Remis à zéro à minuit.
- Modèle d'une session : `message.model` de la dernière entrée assistant du transcript principal, en ignorant `<synthetic>`.
- Les transcripts sont écrits en différé par Claude Code : les chiffres peuvent avoir un tour de retard.

## 7. Configuration et confidentialité

### 7.1 Fichier de config

`~/.config/discord-rich-claude/config.toml`, rechargé quand sa date de modification change :

```toml
client_id = "1234567890"      # ID de l'application Discord
inactif_apres_min = 10
masquer_apres_min = 60
rotation_s = 20

[projets]
# Refusé par défaut : seuls ces dossiers affichent leur nom.
autorises = [
  "/Volumes/MAC-Extended/Workspace-MAC/DiscordRichClaude",
]
```

- Fichier absent ou invalide : aucun projet autorisé, le daemon continue et écrit un avertissement.
- `client_id` absent : pas de connexion à Discord, erreur dans le log.

### 7.2 Liste blanche

- Comparaison sur chemins complets résolus, jamais sur le nom du dossier.
- Un `cwd` égal à un chemin autorisé ou situé dessous (sous-dossier, worktree) est autorisé.
- Nom affiché : dernier élément du chemin autorisé, pas du sous-dossier.

### 7.3 Ce que le daemon garde d'un événement

Liste fermée : `session_id`, `cwd`, `hook_event_name`, `tool_name`, `agent_id`, `transcript_path`, et l'en-tête `X-Claude-Pid`. Tout le reste (texte du prompt, `tool_input`, `last_assistant_message`…) est jeté à la réception, jamais gardé ni écrit dans le log.

`transcript_path` n'est utilisé que s'il est sous `~/.claude/projects/` et finit par `.jsonl`.

### 7.4 Jamais sur Discord

Noms de fichiers, commandes, prompts, branche git, chemins. Un nom de projet uniquement via la liste blanche.

### 7.5 Réseau et fichiers

- Aucun accès réseau : ni télémétrie ni vérification de mise à jour. Seule la connexion IPC locale à Discord.
- Socket : `~/.local/state/discord-rich-claude/daemon.sock`, dossier en 0700, socket en 0600. Chemin sans espace, sous la limite de 104 octets de macOS.
- Log : `~/Library/Logs/discord-rich-claude/daemon.log`, via `logging`. Contenu : type d'événement, identifiant de session, erreurs. Jamais de contenu de prompt ni de chemin de fichier édité.

## 8. Installation et démarrage

- `uv tool install .` fournit la commande `discord-rich-claude` : `run`, `install`, `uninstall`, `status`.
- `install` :
  1. calcule l'ajout des hooks (section 4.1), affiche la différence, attend un « o » explicite ;
  2. relit le fichier : s'il a changé pendant la confirmation, n'écrit rien et demande de relancer ; sinon le sauvegarde en `settings.json.bak-AAAAMMJJ-HHMMSS` (mêmes droits que l'original, jamais écrasée) ;
  3. écrit de façon atomique, avec les droits de l'original, en conservant les hooks existants d'autres outils. Idempotent : nos hooks sont reconnus à la présence de `discord-rich-claude` dans la commande ;
  4. crée la config avec une liste blanche vide si elle n'existe pas (droits 0600, jamais écrasée) ;
  5. crée `~/Library/LaunchAgents/local.discord-rich-claude.plist` (`RunAtLoad`, `KeepAlive`, lance `discord-rich-claude run` par un chemin absolu) et le charge avec `launchctl bootstrap gui/<uid>`.
- `install` et `uninstall` refusent de tourner en root.
- `uninstall` : retire seulement nos hooks et le LaunchAgent (`launchctl bootout`). Garde la config.
- `status` : daemon joignable ou non, Discord connecté ou non, sessions vivantes.
- Commande d'un hook :

  ```sh
  curl -s --max-time 1 --unix-socket "$HOME/.local/state/discord-rich-claude/daemon.sock" -H "X-Claude-Pid: $PPID" --data-binary @- http://localhost/event >/dev/null 2>&1 || true
  ```

  Hook synchrone, `timeout: 2`. `PreToolUse` avec le matcher `*`.
- Étape manuelle, documentée dans le README : créer l'application sur le Developer Portal de Discord avec un nom sans espace (le Portal refuse une espace, erreur 50277 ; ex. `ClaudeCode` ou `Claude·Code`), y déposer le logo sous la clé `logo`, copier l'Application ID dans `client_id`.

## 9. Pannes et reprises

| Panne | Comportement |
|---|---|
| Discord fermé ou redémarré | Tant qu'une session est vivante, nouvel essai toutes les 15 s ; la carte courante est envoyée dès la reconnexion |
| Daemon arrêté | `curl` échoue sans bruit, Claude n'est pas gêné ; l'état se reconstruit (4.1) au prochain lancement. Depuis 14.4, le LaunchAgent n'a plus `KeepAlive` : un crash n'est pas relancé tout seul |
| Ligne de transcript illisible | Ignorée ; notée dans le log si elle porte `usage` ou `model` (les autres lignes ne sont pas analysées) |
| Erreur sur un événement | Notée dans le log, le daemon continue |
| Config invalide | Refus par défaut (7.1) |

Limite connue : après une validation de permission, « Attend ta validation » reste affiché pendant l'exécution de l'outil validé, jusqu'à l'événement suivant. Pas de `PostToolUse` pour la corriger : c'est un événement de plus à chaque outil pour un cas bref.

## 10. Tests

Test d'abord, à chaque étape du plan.

- Unitaires (pytest) :
  - `sessions` : chaque transition de 4.1, priorités de 4.3, sous-agents (premier plan et arrière-plan), inactivité, purge par PID, reconstruction après redémarrage ;
  - `carte` : liste blanche (exact, sous-dossier, homonyme non autorisé, config vide), rotation A/B, formats de nombre, noms de modèle, singulier/pluriel ;
  - `tokens` : doublons à valeurs différentes, ligne incomplète en fin de fichier, ligne illisible, passage de minuit, sous-agents inclus, exclusion du cache lu, `<synthetic>` ignoré ;
  - `config` : absent, invalide, `client_id` manquant, rechargement ;
  - `serveur` : champs hors liste jetés, `transcript_path` hors `~/.claude/projects/` refusé, corps trop gros ;
  - `installation` : settings.json avec des hooks tiers conservés, idempotence, uninstall ne retire que les nôtres.
- Intégration : daemon réel, vrai socket, vrai `curl` avec la commande de hook exacte, client Discord simulé. Discord est un service externe : il est mocké.
- Protocole manuel : vraie carte Discord vue depuis un autre compte ou un téléphone. Parcours : une session, deux sessions, sous-agents en arrière-plan, projet autorisé vs privé, Discord redémarré, daemon tué.

## 11. Lots

| Lot | Contenu | Preuve |
|---|---|---|
| L1 — sonde | Hook temporaire qui journalise les champs de 7.3 et `$PPID`. Vérifie les hypothèses de la section 12. | Journal d'une vraie session avec sous-agents et une demande de permission |
| L2 — cœur | `serveur`, `sessions`, `carte` (sans tokens), `discord`, `config` | La carte suit l'activité en direct sur le profil |
| L3 — tokens | `tokens`, cumul du jour, rotation A/B | Chiffres de la carte égaux à un recomptage indépendant |
| L4 — installation | `install`, `uninstall`, `status`, LaunchAgent, README, CLAUDE.md | Installation sur settings.json réel, redémarrage de la session macOS, carte présente |

## 12. Hypothèses à vérifier en L1

1. Dans un hook synchrone, `$PPID` est le PID du processus Claude Code.
   Résultat (2026-09-18) : confirmée — dans les trois sessions de sonde, `$PPID` était le processus `claude`, le même pour le fil principal et ses sous-agents, et ce pid était mort après `/exit`.
2. Les événements d'un sous-agent portent le `session_id` de la session parente.
   Résultat (2026-09-18) : confirmée — les événements des trois sous-agents Explore portaient le `session_id` de la session parente.
3. `SubagentStop` se déclenche aussi pour les sous-agents en arrière-plan.
   Résultat (2026-09-18) : confirmée — `SubagentStop` part avec `agent_id` et `agent_type` pour chaque sous-agent d'arrière-plan qui se termine. Un sous-agent coupé par `/exit` n'émet rien ; `SessionEnd` le couvre. L'outil qui lance un sous-agent s'appelle bien `Agent`.
4. `PermissionRequest` se déclenche dans le mode de permission habituel de Victor (`auto`) quand une validation est demandée.
   Résultat (2026-09-18) : confirmée — en mode Manual, la demande de validation d'une commande a émis `PermissionRequest` (`tool_name` `Bash`) avant la décision. En mode `auto`, la même commande n'a demandé aucune validation et aucun événement n'est parti, comme attendu.
5. Latence réelle d'un hook synchrone `curl` sur le socket (~10 ms supposé).
   Résultat (2026-09-18) : confirmée — un hook `curl` synchrone sur le socket coûte environ 13 ms (50 appels en 0,65 s ; médiane 13,3 ms pour un petit corps, 21,9 ms pour un `PreToolUse` sur `Write` de 2 Mo).
6. Limite de fréquence de Discord sur la mise à jour d'activité, pour fixer l'intervalle minimal de la section 5.
   Résultat (2026-09-18) : confirmée — la documentation Discord (Setting Rich Presence) limite la mise à jour d'activité à une toutes les 15 secondes ; l'issue discord/discord-api-docs#668 montre qu'un dépassement peut vider la présence au lieu de la mettre en file. Intervalle minimal retenu : 15 s.
7. Emplacement des transcripts de sous-agents : `<dossier du transcript>/<session_id>/subagents/`. Constaté sur une session le 2026-09-18, à confirmer.
   Résultat (2026-09-18) : confirmée — `agent_transcript_path` pointe vers `<dossier du transcript>/<session_id>/subagents/agent-<agent_id>.jsonl` ; fichier présent pour chacun des trois sous-agents Explore.

Constats annexes de la sonde (2026-09-18) :

- Claude Code émet des `SubagentStop` pour des agents internes, sans `SubagentStart` ni `agent_type`, et sans fichier de transcript. Le registre les absorbe : retirer un `agent_id` inconnu ne fait rien.
- `UserPromptSubmit` part aussi quand un sous-agent rend son résultat ou qu'une tâche de fond notifie le fil principal : le fil principal se remet alors au travail, « Réfléchit » est juste.
- Le fil principal émet `Stop` pendant que ses sous-agents d'arrière-plan tournent encore ; la priorité de 4.3 (sous-agents avant fil principal) affiche alors « Pilote N sous-agents ».
- Une session déjà ouverte a rechargé à chaud les hooks ajoutés à `.claude/settings.local.json` et s'est mise à les exécuter. Même comportement attendu pour `~/.claude/settings.json`, à confirmer en Task 11.

Si une hypothèse tombe, le design de la section concernée est revu avant L2.

## 13. Hors périmètre

Windows et Linux, Claude Desktop, coût en dollars, branche git, boutons sur la carte, petites icônes par activité, statistiques historiques (semaine, total), commande pour gérer la liste blanche (en ligne de commande ; le menu la gère depuis la section 15), distribution publique.

Ajouts de la section 14 : Intel et binaire universel, notarisation, widget WidgetKit, commandes CLI `pause` / `resume`.

## 14. Amendement du 2026-11-20 : Rust et widget de barre de menus

### 14.1 Réécriture en Rust

- Un seul binaire Rust, cible `aarch64-apple-darwin`. Raisons : démarrage et mémoire au repos plus faibles, taille de l'installation réduite, pas de Python ni de `uv` à l'exécution, et apprendre Rust.
- Threads et canaux (`std` ou `crossbeam-channel`), sans tokio. Le fil principal appartient à la boucle d'événements de la barre de menus (macOS l'exige).
- Discord : crate `discord-presence` 3.2 (threadée, reconnexion intégrée). Un spike le vérifie avant le portage : connexion, `set_activity`, `clear_activity`, reconnexion après redémarrage de Discord, intervalle de 15 s (hypothèse 6). Si le spike échoue : IPC écrit à la main.
- Spike du 2026-11-20 : connexion, `Ready` et `set_activity` fonctionnent ; après avoir quitté puis relancé Discord, la crate émet `Disconnected` puis `Error`, sans reconnexion ni reprise de l'activité. Verdict : IPC écrit à la main, `discord-presence` retirée.
- Comportement identique à Python : `config.toml` (mêmes clés), chemin du socket, routes `POST /event` et `GET /etat`, en-tête `X-Claude-Pid`, liste fermée de champs (7.3), libellés (section 5), commande de hook (section 8), journal.
- Portage unité par unité avec `rust-anything` : la suite pytest et les cas enregistrés servent de référence, une unité n'est finie que si sa preuve passe. Le Python reste jusqu'à parité (tests d'intégration socket et `curl` repris en Rust), puis il est supprimé.
- Les règles de `CLAUDE.md` valent pour le Rust : `sessions` et `carte` sans entrée-sortie, tests sans Discord réel, sans vrais chemins utilisateur, sans vrai `launchctl`.
- Python supprimé le 2026-11-21.

### 14.2 États

Trois états, tenus en mémoire. Au lancement du daemon (login compris), l'état est toujours « Allumé » : aucun état n'est mémorisé sur disque.

| État | Discord | Hooks reçus | Carte |
|---|---|---|---|
| Allumé | connecté quand une session compte (comportement 5 et 9) | suivis | affichée |
| En pause | connexion gardée si déjà ouverte | suivis, les sessions restent à jour | effacée |
| Arrêté | connexion fermée | répondus `204` et ignorés, rien gardé | aucune |

- Reprise depuis « En pause » : la carte courante est renvoyée aussitôt (dans la limite de 15 s de 5).
- Reprise depuis « Arrêté » : l'état se reconstruit au fil de l'eau (4.1).
- `GET /etat` renvoie aussi `"etat": "allume" | "pause" | "arrete"`, et `status` l'affiche.

### 14.3 Barre de menus

- Bibliothèques : `tray-icon`, `tao`, `muda`.
- Menu : une ligne d'état grisée (« Allumé », « En pause », « Arrêté »), puis « Allumer », « Mettre en pause », « Arrêter », un séparateur, « Quitter ». « Quitter » ferme le daemon ; il ne le relance pas.
- Icône : trois variantes (une par état), monochromes en mode « template » pour suivre le thème clair ou sombre.
- Confidentialité : le menu n'affiche aucun nom de projet, de session ni de chemin (remplacée par 15.2).

### 14.4 Installation et démarrage

- `install` crée `~/Applications/Discord Rich Claude.app` : un bundle minimal avec `Info.plist` (`LSUIElement` à vrai, pas d'icône dans le Dock) et le binaire. Signature ad hoc (`codesign -s -`), sans notarisation.
- Le LaunchAgent lance le binaire du bundle, avec `RunAtLoad` et sans `KeepAlive`, pour que « Quitter » ne le relance pas.
- `install` pose aussi le lien `~/.local/bin/discord-rich-claude` vers le binaire du bundle. Il refuse, sans rien modifier, si une autre entrée occupe ce chemin (par exemple le lien de la version Python posé par `uv tool`). `uninstall` retire ce lien seulement s'il pointe vers le binaire du bundle.
- `uninstall` retire nos hooks, le LaunchAgent et le bundle ; il garde la config. Le « o » explicite sur `settings.json`, le refus de tourner en root, les sauvegardes et les droits de 8 ne changent pas.
- CLI : `run`, `install`, `uninstall`, `status`. Ouvrir l'app (aucun argument) équivaut à `run` ; c'est la façon de relancer après Quitter. Pas de `pause` ni `resume` en ligne de commande : seul le menu change l'état.

## 15. Amendement du 2026-11-21 : projets dans le menu, Clauderune

Là où elle diverge des sections précédentes, cette section fait foi.

### 15.1 Alias

Un projet de la liste blanche peut porter un alias, affiché sur Discord à la place du nom de son dossier :

```toml
[projets]
autorises = [
  "~/Workspace/Perso/discord-rich-claude",
]

[projets.alias]
"~/Workspace/Perso/discord-rich-claude" = "DiscordRichClaude"
```

- Clé : un chemin de `autorises`, comparé après résolution, comme en 7.2. Une clé qui ne désigne aucun chemin autorisé rend la config invalide.
- Nom affiché (remplace la dernière puce de 7.2) : l'alias du chemin autorisé s'il en a un, sinon le dernier élément de ce chemin. Vaut aussi pour un sous-dossier ou un worktree.
- Règles : un texte, sans espaces au début ni à la fin, de 1 à 32 caractères (comptés en caractères, pas en octets), sans caractère de contrôle. Un alias hors règles rend la config invalide (7.1 : rien d'affiché). Retomber sur le nom du dossier montrerait le nom que l'alias devait cacher.
- Depuis le menu, un alias vide ou égal au nom du dossier n'est pas écrit : le projet n'a plus d'alias.
- Deux projets peuvent porter le même alias.
- Le journal ne cite ni la clé ni l'alias d'une erreur d'alias.

### 15.2 Menu « Projets »

Remplace la dernière puce de 14.3 : le menu montre les projets de la liste blanche (nom affiché et chemin), jamais de session ni de projet hors de la liste.

```
Allumé
Allumer
Mettre en pause
Arrêter
──────────
Projets ▸   AURA ▸
            DiscordRichClaude ▸   ~/Workspace/Perso/discord-rich-claude   (grisé)
            ──────────            ──────────
            Ajouter un projet…    Renommer…
                                  Changer le dossier…
                                  Retirer…
──────────
Quitter
```

- Projets triés par nom affiché, sans tenir compte de la casse. Liste vide : une ligne grisée « Aucun projet », puis « Ajouter un projet… ». Config invalide ou en lien symbolique : une ligne grisée « config.toml invalide », puis « Ajouter un projet… » (qui affichera l'erreur).
- Chemin affiché sous la forme `~/…` quand il est sous le dossier personnel.
- Le menu « Projets » est disponible dans les trois états.
- Il se reconstruit après une modification faite par le menu, et quand le daemon recharge une config modifiée à la main (boucle de contrôle, 4.4).

Actions et libellés, codés en dur. Titre de tous les dialogues : « Clauderune ».

- « Ajouter un projet… » : sélecteur de dossier « Choisir le dossier du projet ». Puis champ « Nom affiché sur Discord : », prérempli avec le nom du dossier, boutons « Annuler » et « OK ».
- « Renommer… » : même champ, prérempli avec le nom affiché.
- « Changer le dossier… » : sélecteur « Choisir le nouveau dossier du projet ». L'alias est gardé.
- « Retirer… » : « Retirer « <nom affiché> » des projets affichés ? », boutons « Annuler » et « Retirer ». L'alias part avec le projet.
- « Annuler » ne change rien.
- Erreurs, dans une alerte avec un bouton « OK » :
  - « Ce dossier est déjà dans la liste. » (ajout, ou changement vers un dossier déjà autorisé ; comparaison sur chemins résolus) ;
  - « Nom invalide : 1 à 32 caractères, sans caractère de contrôle. » ;
  - « config.toml est invalide : corrige-la avant de modifier les projets. » ;
  - « config.toml est un lien symbolique : modifie-la à la main. » ;
  - « Choisis un dossier de projet, pas la racine ni le dossier personnel. » (ajout ou changement vers `/` ou le dossier personnel) ;
  - « Impossible d'écrire config.toml (voir le journal). ».
- Dialogues : `/usr/bin/osascript` (chemin absolu), lancé sur un fil à part pour que le menu reste réactif. Les textes (libellés, nom prérempli) passent en arguments (`on run argv`), jamais collés dans le source AppleScript. Une seule édition à la fois : un clic pendant une édition en cours est ignoré. Un échec d'`osascript` vaut une annulation ; il est journalisé (genre d'erreur ou code de sortie, jamais de texte). L'action vise le projet sous le curseur au moment du clic.
- Journal : « projets modifiés depuis le menu », sans chemin ni alias.

### 15.3 Écriture de `config.toml`

- Le menu écrit `config.toml` ; `install` le crée toujours s'il est absent (8).
- Avant d'écrire, le fichier est relu et validé (7.1, 15.1). Absent : on part de la config par défaut. Invalide ou lien symbolique : refus, aucune écriture, alerte d'erreur.
- Réécriture complète depuis le modèle commenté : `client_id`, `inactif_apres_min`, `masquer_apres_min`, `rotation_s`, `[projets] autorises`, `[projets.alias]` (table omise si vide). Les valeurs gardent leur forme écrite (chemins en `~/…`, entiers ou décimaux). Une valeur absente est écrite avec sa valeur par défaut. Les commentaires personnels et les clés inconnues sont perdus.
- Un dossier ajouté par le menu s'écrit en `~/…` s'il est sous le dossier personnel, sinon en chemin absolu.
- Avant d'écrire, le texte rendu est relu et validé ; s'il ne redonne pas la même liste blanche et les mêmes alias, rien n'est écrit (« Impossible d'écrire config.toml (voir le journal). »).
- Écriture atomique : fichier temporaire dans le même dossier, en 0600, puis `rename`. Le fichier final est en 0600.
- Après l'écriture, le daemon recharge la config tout de suite, sans attendre la boucle de contrôle.

### 15.4 Clauderune

- Nom d'affichage de l'app : « Clauderune ». `install` crée `~/Applications/Clauderune.app`, avec `CFBundleName` et `CFBundleDisplayName` à « Clauderune ». Le tooltip de l'icône de barre de menus dit « Clauderune ».
- Inchangés : le binaire `discord-rich-claude`, `CFBundleIdentifier` et label du LaunchAgent `local.discord-rich-claude`, `~/.config/discord-rich-claude`, le journal, le socket, la commande de hook, le lien `~/.local/bin/discord-rich-claude`.
- Migration : `install` retire `~/Applications/Discord Rich Claude.app` s'il existe (jamais à travers un lien symbolique). Un lien `~/.local/bin/discord-rich-claude` qui pointe vers le binaire de l'ancien bundle compte comme le nôtre : il est remplacé, pas refusé. `uninstall` retire les deux bundles et un lien vers l'un ou l'autre.
- L'ancien bundle est retiré en dernier, après le LaunchAgent et le lien ; un échec de ce retrait laisse l'app en place, l'installation réussit quand même.
- `install` refuse, sans rien modifier, si l'app tourne (le socket répond) : « l'app tourne : choisis « Quitter » dans son menu, puis relance install ».
- `uninstall` retire le lien même si un bundle résiste, et nomme le bundle fautif.
- Icône d'app : pixel art original (bulle de chat blurple, astérisque terracotta, fond marine), sans élément repris d'un jeu. Source `assets/clauderune.png` (128 × 128), généré avec PixelLab. `assets/AppIcon.icns` en est tiré (`iconutil`, agrandi au plus proche voisin) et embarqué dans le binaire. `install` l'écrit dans `Contents/Resources/AppIcon.icns`, `CFBundleIconFile` vaut `AppIcon`.
- Icône de barre de menus : le même motif en monochrome (template), dessiné à la main sur une grille de 18 × 18 pixels logiques, rendue en 36 × 36. Trois variantes : Allumé, bulle pleine avec l'astérisque en creux ; En pause, contour de bulle et deux barres ; Arrêté, contour de bulle seul.
- Côté Discord, rien ne change : le nom de l'application dans le Developer Portal et l'image `logo` restent.
- Aucune crate ajoutée.

## 16. Amendement du 2026-12-22 : personnages

Là où elle diverge des sections précédentes, cette section fait foi. Validée par Victor le 2026-12-22.

### 16.1 Intention et périmètre

Demande de Victor (2026-12-22) : la grande image de la carte, fixe aujourd'hui (`logo`), devient un personnage animé qui change avec ce que fait Claude. Le personnage se choisit depuis la barre de menus, et d'autres peuvent être ajoutés plus tard.

Objectifs de ce lot :

- Une image par humeur (16.3), animée (GIF) ou fixe.
- Plusieurs personnages, un seul actif, choisi dans le menu.
- Ajouter un personnage sans recompiler.
- Sans personnage, la carte reste exactement celle d'aujourd'hui.

Hors périmètre de ce lot :

- Le personnage original livré avec l'app, et son art (lot suivant, 16.9).
- Renommer ou retirer un pack depuis le menu, et y saisir les images des autres humeurs : cela se fait à la main dans `config.toml`.
- La vidéo (Discord n'affiche que des images) et les fichiers locaux (16.2).
- Une image par libellé d'activité, un personnage par projet, une petite image au choix.

À ne jamais produire :

- Un personnage de jeu, ou toute image sous droits d'un tiers, dans le dépôt. Décision de Victor, 2026-12-22 : ces packs vivent dans sa config, hors dépôt. Même règle que l'icône de 15.4.
- Une config valide dont la carte disparaît à cause d'une image.
- Des packs perdus quand le menu réécrit `config.toml`.
- Une URL que Discord refuse : un refus coupe la connexion (16.2, points 5 et 6). La limite de 256 caractères l'écarte.

Ce que ce lot ne garantit pas : une image qui s'affiche. Une adresse morte donne une image cassée sous un texte intact (16.2, point 9), et le daemon, sans réseau, ne peut pas le savoir.

### 16.2 Ce que Discord accepte (sondes du 2026-12-22)

Quatre sondes par l'IPC local, sur le client Discord de Victor, avec des GIFs de 1080 × 1080 (418 et 434 Ko) servis par `raw.githubusercontent.com`.

1. Une URL `https` dans `large_image` est acceptée. Discord renvoie un identifiant `mp:external/<empreinte>/https/<hôte>/<chemin>`. Confirmée.
2. Un GIF passé ainsi s'anime, sur desktop et sur mobile. Confirmée (vu par Victor).
3. Le passage d'une image à une autre est net. Un court trou au premier affichage d'une image, plus ensuite. Confirmée (vu par Victor, alternance toutes les 10 s).
4. La même URL redonne le même identifiant. Constaté.
5. Longueur de l'URL : 256 caractères, acceptée et rendue ; 257, acceptée mais `large_image` revient vide, l'image est perdue sans erreur ; 512, refusée (`ERROR`, code 4000, « length must be less than or equal to 300 characters long »). Entre 258 et 300 : non essayé. Limite retenue : 256.
6. Un refus (`evt: ERROR`) fait échouer l'envoi dans `presence` : déconnexion, puis nouvel essai, comme pour un `details` trop long (5).
7. Une clé d'asset inconnue est ignorée sans erreur : la carte est acceptée, le champ revient vide. Sur l'application de Victor, la clé `logo` ne se résout pas, ni en `large_image` ni en `small_image` (pas de badge, vu par Victor). La carte d'aujourd'hui montre donc l'icône de l'application par repli de Discord, pas l'asset `logo` de la section 5.
8. Un `small_image` en URL s'affiche en badge sur le coin d'un `large_image` en URL. Confirmée (vu par Victor).
9. Une URL qui répond 404 est acceptée : le texte de la carte reste, la grande image est cassée. Confirmée (vu par Victor).
10. URL valides de forme mais sans image : `https://` seul, acceptée, `large_image` revient vide ; `https://localhost/a.gif` et un hôte inexistant, acceptées avec un identifiant. Aucun refus sous 257 caractères dans ces essais.

Conséquences :

- L'image doit être en ligne, à une URL publique : ce sont les serveurs de Discord qui la chargent. Ni fichier local (`file://`), ni `localhost`.
- L'URL d'origine reste lisible dans l'identifiant renvoyé : elle est publique.
- Discord ne dit jamais qu'une image manque. Seule la longueur provoque un refus.

Non vérifié, sans effet sur ce lot : poids et dimensions maximales d'un GIF, hébergeurs autres que `raw.githubusercontent.com`, ce que Discord montre quand le fichier change sous la même URL, les longueurs de 258 à 300.

### 16.3 Humeurs

Cinq humeurs, liste fermée. L'humeur se déduit de l'activité affichée (4.3), avec les mêmes priorités :

| Humeur | Activités |
|---|---|
| `dort` | « Inactif » |
| `pilote` | « Pilote N sous-agents », « Pilote 1 sous-agent », « Pilote des sous-agents » |
| `attend` | « Attend ta validation », « Attend ta réponse » |
| `reflechit` | « Réfléchit », « Lit le code », « Cherche sur le web » |
| `construit` | « Écrit du code », « Lance une commande », « Travaille » |

- Toute activité a une humeur. Un libellé ajouté plus tard sans humeur ne passe pas : erreur de compilation ou test rouge.
- Coût à prévoir : l'activité est aujourd'hui un texte (`Session.activite`, `libelle_outil`, `activite_affichee` dans `sessions`). Tenir la règle ci-dessus demande d'abord un type d'activité fermé, aux libellés inchangés. Faire correspondre des textes ne suffit pas.
- `sessions` et `carte` restent sans entrée-sortie.
- Cinq humeurs plutôt qu'une image par libellé : moins d'images à produire par personnage, et l'image change moins souvent que le texte. Décision de Victor, 2026-12-22.

### 16.4 Config

```toml
personnage = "Chara"

[personnages.Chara]
defaut = "https://exemple.org/chara.gif"
pilote = "https://exemple.org/chara-pilote.gif"
dort   = "https://exemple.org/chara-dort.gif"
```

- `personnage` : nom du pack actif. Absent ou vide : aucun personnage. Un nom sans pack du même nom (comparaison exacte, casse comprise) rend la config invalide.
- `[personnages.<nom>]` : un pack. Le nom suit les règles d'un alias (15.1). Pas de limite au nombre de packs.
- Clés d'un pack, liste fermée : `defaut`, `reflechit`, `construit`, `pilote`, `attend`, `dort`. Au moins une. Une clé inconnue rend la config invalide : une faute de frappe ne passe pas en silence.
- Valeur : une URL. Elle commence par `https://` suivi aussitôt d'une lettre ou d'un chiffre ASCII, n'a pas de `@` avant le premier `/`, `?` ou `#`, fait au plus 256 caractères, et ne contient que des caractères ASCII imprimables, sans espace. Sinon la config est invalide. L'adresse est lisible par qui voit la carte : un identifiant n'a rien à y faire.
- Image d'une humeur : la clé de l'humeur ; sinon `defaut` ; sinon pas de personnage pour cette humeur, et la carte est celle d'aujourd'hui.
- Config invalide : comportement de 7.1. Rien n'est affiché, un avertissement part au journal, le menu dit « config.toml invalide ». Une faute dans un pack, même inactif, coupe donc la carte, comme une faute d'alias : un repli silencieux sur le logo cacherait la faute. Décision de Victor, 2026-12-22.
- Le journal ne cite ni le nom d'un pack ni une URL, seulement le genre d'erreur.

### 16.5 La carte

Avec un personnage actif et une image pour l'humeur de la session affichée :

```
JOUE À
ClaudeCode
[GIF du personnage]   Écrit du code · DiscordRichClaude
      (badge : logo)  Opus 5 · 445 k tokens
                      01:23:45 écoulé
```

- `large_image` : l'URL. `large_text` : « Claude Code », inchangé.
- `small_image` : `logo` (clé d'asset). `small_text` : « Claude Code ». Choix de rédaction : le logo garde l'identité Claude Code sur la carte. Le badge ne paraît que si l'asset `logo` existe dans le Developer Portal (étape manuelle de 8) ; sinon Discord l'ignore sans erreur (16.2, point 7).
- Sinon : la carte de la section 5, sans `small_image`. Rien ne change pour qui n'a pas de personnage.
- L'envoi ne change pas : seulement si la carte a changé, au plus une fois par 15 s. L'image fait partie de la carte comparée.
- `details`, `state`, chrono, masquage et états (14.2) : inchangés.

### 16.6 Menu « Personnage »

```
Allumé
Allumer
Mettre en pause
Arrêter
──────────
Projets ▸
Personnage ▸   ✓ Aucun
               ──────────
                 Chara
                 Sayori
               ──────────
               Ajouter un personnage…
──────────
Quitter
```

Choisir :

- Une coche sur la ligne active. « Aucun » : pas de personnage.
- Packs triés par nom, sans tenir compte de la casse. Aucun pack : « Aucun » coché, puis « Ajouter un personnage… ».
- Config invalide ou en lien symbolique : une ligne grisée « config.toml invalide », puis « Ajouter un personnage… » (qui affichera l'erreur).
- Disponible dans les trois états. Reconstruit dans les mêmes cas que « Projets » (15.2).
- Un clic écrit `personnage` dans `config.toml` (16.7). « Aucun » retire la clé. Un clic sur la ligne déjà cochée n'écrit rien. Pas de confirmation.
- Les coches sont remises d'après la config après chaque clic, quel qu'en soit le résultat (ligne déjà cochée, clic ignoré pendant une autre édition, écriture en échec). La bibliothèque de menu inverse la coche d'elle-même à chaque clic, avant de prévenir l'app (`muda` 0.15.3) : sans cette remise, le menu mentirait.
- Un clic sur un personnage retiré à la main depuis la construction du menu n'écrit rien et n'alerte pas ; la ligne disparaît à la reconstruction. Exception : si `personnage` nomme encore le pack retiré, la config est invalide, avec l'alerte correspondante.

Ajouter (décision de Victor, 2026-12-22 : ajout simple) :

- « Ajouter un personnage… » : champ « Nom du personnage : », vide, boutons « Annuler » et « OK ». Puis champ « Adresse de l'image (https://…) : », vide, mêmes boutons.
- Le pack est écrit avec la seule clé `defaut`, et devient le personnage actif. Choix de rédaction : celui qui ajoute veut voir le résultat sur sa carte.
- Les images des autres humeurs, le renommage et le retrait se font à la main dans `config.toml`.
- « Annuler », à l'une ou l'autre étape, ne change rien.
- Le nom et l'adresse saisis sont rognés (espaces et retours à la ligne autour) avant contrôle.

Erreurs, dans une alerte avec un bouton « OK ». Titre de tous les dialogues : « Clauderune ».

- « Nom invalide : 1 à 32 caractères, sans caractère de contrôle. » ;
- « Ce personnage existe déjà. » (comparaison exacte) ;
- « Adresse invalide : elle doit commencer par https:// et faire au plus 256 caractères. » (toute adresse refusée par 16.4) ;
- « config.toml est invalide : corrige-la avant de changer de personnage. » ;
- « config.toml est un lien symbolique : modifie-la à la main. » ;
- « Impossible d'écrire config.toml (voir le journal). ».

Comme en 15.2 : dialogues par `/usr/bin/osascript` sur un fil à part, textes passés en arguments, une seule édition à la fois (projets compris), un échec d'`osascript` vaut une annulation.

Après toute édition, qu'elle ait écrit ou non, la config est rechargée : une modification faite à la main part sur la carte sans attendre le tour de contrôle.

Journal : « personnage changé depuis le menu » et « personnage ajouté depuis le menu », sans nom ni adresse.

### 16.7 Écriture de `config.toml`

Complète 15.3.

- La réécriture complète garde `personnage` et tous les `[personnages.<nom>]`, que l'écriture vienne du menu « Projets » ou du menu « Personnage ». Les autres clés inconnues et les commentaires personnels restent perdus.
- Fichier rendu : `personnage` avec les clés de tête, avant `[projets]` (omise s'il n'y a aucun personnage) ; les packs après `[projets.alias]`, triés par nom, clés dans l'ordre `defaut`, `reflechit`, `construit`, `pilote`, `attend`, `dort`.
- Dans le fichier, les packs suivent l'ordre exact des caractères du nom (`Zed` avant `bob`) ; dans le menu, le tri ignore la casse.
- Le nom d'un pack est toujours réécrit entre guillemets (`[personnages."Chara"]`).
- Relecture avant écriture (15.3) : le texte rendu doit aussi redonner le même `personnage` et les mêmes packs, sinon rien n'est écrit.
- Un ajout par le menu écrit, en une seule fois, le nouveau pack et `personnage`.

### 16.8 Confidentialité, réseau, dépendances

- 7.5 reste vrai : le daemon n'ouvre aucune connexion réseau. Il passe une URL à Discord par l'IPC local, et Discord charge l'image. Dépendance nouvelle, de fait : l'hébergeur de l'image.
- Complète 7.4 : une URL de pack part sur Discord telle quelle, et reste lisible par qui voit la carte. Ne jamais y mettre de jeton ni de nom privé. C'est la seule donnée nouvelle envoyée à Discord ; elle vient de la config, jamais d'un événement. 7.3 ne change pas.
- Aucune crate ajoutée.
- README : un exemple de pack, le rappel que l'image doit être en ligne et que son URL est publique, et la façon la plus simple de l'obtenir (copier l'adresse d'une image déjà en ligne, ou déposer la sienne dans un dépôt public).

### 16.9 Approches

- A. Packs dans `config.toml`. Un seul fichier, un seul rechargement, une seule validation. Coût : la réécriture complète de 15.3 doit apprendre à garder les packs ; une installation neuve n'a pas de personnage.
- B. A, plus un personnage original intégré au binaire (URLs du dépôt). Coût : dépôt public, URLs figées par tag, règle à fixer quand un pack de la config porte le même nom.
- C. Un fichier par pack dans un dossier dédié. Écartée : un dossier de plus à surveiller, de nouveaux chemins à tester, et le partage de packs n'est pas demandé.

Décision de Victor, 2026-12-22 : A pour ce lot, B au lot suivant.

Lot suivant, design à part : un personnage original en pixel art (PixelLab, agrandi au plus proche voisin), hébergé en ligne et intégré au binaire. Hébergement : Victor envisage (2026-12-22) un dépôt public à part qui regroupe tous les GIFs ; le lot suivant tranchera entre ce dépôt et celui-ci.

### 16.10 Tests et preuve

Les règles de la section 10 et de `CLAUDE.md` valent : Discord mocké, aucun vrai chemin utilisateur, aucun vrai `osascript`.

- Chaque refus de 16.4 a un test, vu échouer avant d'y croire.
- Sans `personnage`, le JSON envoyé à Discord est identique à celui d'aujourd'hui : pas de `small_image`.
- Chaque activité de 4.2 et 4.3 donne l'humeur de 16.3.
- Après une édition de projet, `personnage` et les packs sont intacts dans le fichier réécrit.
- Après un clic qui n'écrit rien, la coche est revenue sur le personnage de la config. Pas de test automatique (muda ne s'exécute pas sans interface) : cela se vérifie à la main. Le test `clic_sans_ecriture_garde_l_actif` prouve seulement que la config n'a pas changé.
- Les tests n'utilisent que des URL factices (`https://exemple.org/…`). Aucune image n'entre dans le dépôt pour ce lot.
- Preuve en vrai, par Victor, avec les packs de sa propre config : ajouter un personnage par le menu et voir son image sur Discord ; ajouter à la main l'image d'une autre humeur et la voir suivre l'activité ; revenir à « Aucun » ; ajouter un projet par le menu et retrouver ses packs.

### 16.11 Laissé au constructeur

- La forme de l'humeur dans le code et l'endroit où vit la correspondance de 16.3, tant que `sessions` et `carte` restent pures.
- Les types de `Carte` (l'image n'est plus une constante).
- Les identifiants des lignes du menu.

## 17. Amendement du 2026-12-22 : personnage original

Là où elle diverge des sections précédentes, cette section fait foi. Validée par Victor le 2026-12-22. Chantiers 1 et 2 faits le 2026-12-23 (tag `runa-v1` du dépôt d'images, preuve en 17.8) ; le chantier 3 est fait le 2026-12-23 (section 18, preuve en 18.9).

### 17.1 Intention et périmètre

Demande de Victor (2026-12-22) : le lot annoncé en 16.9. L'app doit pouvoir livrer un personnage à elle, pour qu'une installation neuve ne reste pas sans image. Ce personnage doit faire penser à Deltarune, d'où vient le nom Clauderune. Victor veut aussi pouvoir en créer d'autres plus tard sans tout réinventer : la méthode est gardée dans un skill.

Le lot se fait en trois chantiers. Cette section couvre les deux premiers, qui avancent ensemble : la fabrication a besoin d'une maison durable dès sa première image, et la sonde de 17.8 d'une adresse publique avant le premier tag.

1. Le personnage, sa fabrication et le skill (17.2 à 17.6).
2. L'hébergement des images (17.7).
3. Le pack intégré au binaire : design à part, écrit quand les images sont en ligne. Aucun code de l'app ne change avant.

Ordre de travail :

1. Un dépôt git local, voisin de celui de l'app, créé par l'agent. Première tâche : y ranger le sprite retenu et les images des animations déjà faites, en PNG. Jusque-là ils ne sont que dans le compte PixelLab et dans un dossier temporaire.
2. Le script, les planches, les réglages, les GIF, le skill : commits locaux.
3. Victor crée le dépôt sur GitHub et pousse une branche. La licence (17.7) est dans le dépôt avant ce premier push.
4. Sonde sur Discord (17.8), corrections, puis tag et preuve en vrai.

Objectifs :

- Un personnage original, cinq GIF, un par humeur de 16.3.
- Une fabrication qu'on peut rejouer : mêmes entrées, mêmes images.
- Un skill qui guide la création d'un autre personnage.
- Des images en ligne, à des adresses dont le contenu ne change plus.

Hors périmètre :

- Le code de l'app (chantier 3). D'ici là, Runa s'utilise comme n'importe quel pack de 16.4, par le menu ou à la main.
- Un deuxième personnage.
- Le badge `logo` (16.2, point 7).

À ne jamais produire :

- Un personnage, un emblème, un sprite, une police ou une capture repris d'un jeu, Deltarune compris. L'hommage passe par des motifs redessinés (17.2). Même règle que 15.4 et 16.1.
- Une image gardée sans que Victor l'ait vue et acceptée sur une planche (17.5).
- Une consigne envoyée à PixelLab qui cite Victor, le projet ou un nom privé.
- Une adresse d'image dont le contenu change : une image corrigée sort sous un nouveau tag (17.7).

### 17.2 Le personnage

Décisions de Victor, 2026-12-22, prises sur trois planches : 8 candidats ; 2 rendus × 4 décors ; 4 animations de sonde.

- Son nom : Runa, pour la « rune » de Deltarune et de Clauderune. Ce n'est le nom d'aucun personnage du jeu. Il s'affichera dans le menu « Personnage » et s'écrit, en minuscules, dans l'adresse des images (17.7).
- Une mage aux runes, chibi (« une mage » : décision de Victor, 2026-12-23) : capuche bleu marine à cornes claires, doublure orange, tunique orange, cape courte, bâton surmonté d'une étoile orange. Les couleurs rappellent celles de l'icône (15.4).
- Sprite de 64 × 64 pixels, vu de face, généré par PixelLab. Rendu d'origine, détaillé et ombré. Le rendu à plat (aplats, 13 couleurs, contour épais) a été essayé et écarté par Victor.
- Référence à Deltarune : le décor. Fond noir, deux grilles violettes qui défilent en diagonale, en sens inverse, l'une plus sombre que l'autre. Le script dessine ce décor (17.4) ; rien n'est repris du jeu. Écartés sur planche : un petit cœur rouge à côté de la mage, une boîte de dialogue à bord blanc sous lui.
- L'identifiant PixelLab du personnage n'est écrit dans aucun dépôt : il ouvre ses téléchargements sans autre clé. Le dépôt d'images garde les fichiers eux-mêmes (17.7), ce qui suffit à refaire le montage.

Les cinq scènes. Le geste vient de l'animation, l'accessoire est ajouté au montage. Chaque ligne est une proposition tant que Victor ne l'a pas acceptée sur planche :

| Humeur | Geste | Accessoire |
|---|---|---|
| `reflechit` | main au menton, tête penchée | une rune orange qui tourne au-dessus de la tête |
| `construit` | lève le bâton, l'étoile lance un éclat | des étincelles orange |
| `pilote` | bâton levé, bras tendu | trois familiers en orbite |
| `attend` | regarde devant lui, se balance | un « ? » |
| `dort` | yeux fermés, tête qui tombe | « Zzz » |

- Un accessoire qui ne se lit pas à la plus petite taille d'affichage (17.5) est grossi ou retiré.
- `attend` : le modèle d'animation « respiration » de PixelLab a été essayé et écarté par Victor (le visage saute sur l'avant-dernière image). Le geste se demande par une consigne écrite.
- Les trois autres animations de sonde (`reflechit`, `construit`, `dort`) sont des candidates, pas des acquis : Victor les rejuge sur la planche des animations brutes. `pilote` n'a pas encore d'animation.
- Décisions de Victor, 2026-12-23, sur planches. Les trois gestes de sonde sont gardés. `pilote` et `attend`, générés ce jour-là par consigne écrite dans deux modes, sont gardés dans le mode « pixminimax » ; l'autre mode fermait les yeux du personnage. Les cinq scènes sont validées une à une sur la planche finale : la rune tourne, l'éclat de `construit` vient de l'animation et trois étincelles le suivent, les familiers de `pilote` sont trois feux follets clairs en orbite, le « ? » flotte, trois « Z » montent.
- `defaut` n'est pas fourni : les cinq humeurs ont leur image.

### 17.3 Format des GIF

Valeurs de départ, tirées des maquettes. La sonde de 17.8 les confirme ou les corrige avant le premier tag.

- Cadre carré, de côté multiple de 16 pixels (le pas de la grille) : 80 ou 96. Le même cadre pour les cinq GIF. Le choix se fait à l'œil, sur Discord (17.8) : 80 montre le personnage plus gros, 96 plus de décor autour. La règle de départ, « 80 si tous les gestes y tiennent, sinon 96 », a été corrigée après la sonde du 2026-12-23.
- Agrandissement × 8 au plus proche voisin : 640 ou 768 pixels de côté. Jamais d'échelle non entière, jamais de lissage.
- 16 images, 8 images par seconde, boucle infinie de 2 s. Chaque grille avance d'un pixel par image : la boucle est sans raccord.
- Fond opaque, pas de transparence.
- 64 couleurs au plus, sans tramage.
- 500 Ko au plus par GIF. Maquette mesurée : 282 Ko en 640 × 640. Les sondes de 16.2 sont passées à 434 Ko.
- Noms de fichiers : `<humeur>.gif`, avec les clés de 16.4.
- Runa : cadre 96, GIF de 768 × 768, de 377 à 469 Ko. Décision de Victor après la sonde (17.8), validée sur planche le 2026-12-23. Le personnage occupe, dans le canevas de 88 pixels des animations, les colonnes 14 à 78 et les lignes 12 à 74 : il tient aussi dans 80, où les mêmes scènes faisaient de 271 à 401 Ko. La grille qui défile change chaque image en entier et pèse l'essentiel du fichier. En 96, `pilote` passait la limite (509 596 octets) : son balancement tient désormais chaque image deux images de sortie (423 564 octets), ce que Victor a accepté sur planche.

### 17.4 Fabrication

Approche retenue (17.9) : l'IA anime, un script monte.

1. Sprite : PixelLab, depuis une description. Plusieurs candidats, Victor choisit sur planche.
2. Animation : PixelLab, une par humeur, vue de face seulement, 8 images, depuis une consigne qui ne décrit que le geste. Une animation ratée se relance, trois essais au plus par geste ; au-delà, l'agent propose à Victor le secours C de 17.9. La consigne et le mode qui ont marché sont notés dans le dépôt d'images.
3. Montage : un script local, dans le dépôt d'images. Entrées : les images de l'animation (PNG), les accessoires (PNG dessinés au pixel), un fichier de réglages par personnage. Sortie : les cinq GIF au format de 17.3.
4. Contrôle : le script vérifie ce qui se mesure (17.8). Victor juge le reste sur planche (17.5).

- Le fichier de réglages dit, par humeur : quelles images garder et dans quel ordre, où poser l'accessoire à chaque image, où poser le sprite dans le cadre. Une animation qui ne revient pas à sa pose de départ se joue en aller-retour.
- Le script n'ouvre aucune connexion. PixelLab est appelé par l'agent, par son serveur MCP ; les images téléchargées sont rangées dans le dépôt d'images avant le montage.
- Mêmes entrées et mêmes réglages : mêmes GIF, comparés image par image.
- Outil : `ffmpeg`, déjà sur la machine de Victor. Un autre outil ne s'ajoute qu'avec sa raison écrite dans le README du dépôt d'images. La liste fermée de crates de 7.5 ne vaut que pour l'app.
- La règle « aucune image dans le dépôt » de `CLAUDE.md` reste vraie pour le dépôt de l'app.

Constats du 2026-12-22, à porter dans le skill :

- Depuis un texte, PixelLab ne dessine que des humanoïdes, ou un quadrupède d'après un modèle.
- Le mode de génération par défaut ignore la consigne d'aplats. Un rendu à plat demande une variante, plus chère.
- À 64 pixels, l'animation IA garde le personnage : capuche, cornes, bâton et tunique tiennent sur les 4 essais. À 32 pixels, sur un autre projet de Victor, elle avait dérivé.
- L'IA ne dessine pas les accessoires : sa consigne ne prend que le mouvement.
- Coûts constatés : 2 générations pour un sprite de 64 pixels, 1 à 3 pour une animation de face, 10 pour une variante. Dépensé pendant le design : 32 générations ; 4 de plus le 2026-12-23 pour `pilote` et `attend`, soit 36 en tout.
- Droits, d'après les conditions de PixelLab lues le 2026-12-22 (mises à jour le 2026-10-30) : l'utilisateur garde la propriété de ce qu'il crée et peut l'utiliser, le modifier et le diffuser pour tout usage, sauf pour entraîner d'autres modèles sans leur accord écrit. Aucune mention de PixelLab n'est demandée. Rien n'est dit sur la fin d'un abonnement.
- Conséquence : la licence CC BY 4.0 (17.7) laisse un tiers réutiliser les images, alors que les conditions de PixelLab interdisent d'entraîner un modèle avec. Les conditions ne disent pas comment les deux s'accordent. Le README du dépôt d'images dit d'où viennent les images et rappelle cette limite. Choix de rédaction. Décision de Victor, 2026-12-23 : c'est un simple rappel, qui ne modifie pas la licence ; les textes ne disent pas que la limite « s'ajoute » à CC BY 4.0.

### 17.5 Planches

- Une planche est une page HTML locale. Elle montre chaque image en grand, pixels nets, puis aux tailles de la carte Discord, lissées comme Discord les affiche, sur fond sombre et sur fond clair.
- Trois moments : le choix du sprite, les animations brutes, les GIF finaux.
- Tailles d'affichage : celles que mesure la sonde de 17.8. Avant elle : 120, 90 et 60 pixels.
- La page qui fabrique une planche vit dans le dépôt d'images. Une planche produite n'y entre pas.

### 17.6 Skill

- Un skill de projet, dans le dépôt d'images, pour qu'il voyage avec le script et les sources. Choix de rédaction.
- Il guide la création d'un personnage de bout en bout : description, candidats, choix, animations, réglages, montage, planches, contrôle, commit. Il s'arrête avant le tag et le push, qui reviennent à Victor.
- Il porte les règles de 17.1 (« à ne jamais produire »), une validation de Victor par planche, les constats de 17.4 et les consignes qui ont marché pour Runa.
- Dépenses : le coût est annoncé avant chaque série de générations. Jusqu'à 20 générations pour une série, l'agent annonce et lance ; au-delà, il attend l'accord de Victor. Choix de rédaction.
- Il demande le serveur MCP PixelLab et `ffmpeg`. Sans l'un des deux, il le dit et s'arrête.
- Il est essayé à froid avant d'être tenu pour bon : un agent qui ne connaît pas cette session s'en sert pour refaire le montage de Runa depuis les fichiers rangés, sans rien générer. Ce qui le fait buter est corrigé dans le skill.
- Il ne modifie pas l'app, n'écrit pas dans `config.toml` et ne pousse rien.

### 17.7 Hébergement

Décisions de Victor, 2026-12-22 : un dépôt GitHub public à part, `VictorCyprien/pixel-gifs`, pensé pour tous ses GIF, pas seulement ceux de cette app.

- Il ne contient que des images originales, qui sont à Victor. Les personnages de jeux (16.1) n'y entrent pas : le dépôt est public et son historique ne s'efface pas.
- Création du dépôt sur GitHub, tags et push : par Victor. L'agent crée le dépôt local et y commite (17.1).
- Contenu : par personnage, les sources (sprite, images d'animation, accessoires), les réglages, les consignes qui ont marché, les cinq GIF. Plus le script, le skill, un README, les licences.
- Licences : images en CC BY 4.0, script et skill en MIT, comme l'app. Les cartes de pixels des accessoires, qui en sont le dessin, suivent les images ; les réglages, les consignes et le README suivent le code. Choix de rédaction.
- Historique du dépôt d'images : les messages de commit ne portent pas de lien de session, et les commits gardent l'adresse e-mail de git de Victor. Décisions de Victor, 2026-12-23, avant le premier push : un historique public ne s'efface pas.
- Tags : un par personnage et par version, `<personnage>-v<n>`. Corriger un personnage ne change pas l'adresse des autres. Choix de rédaction.
- Adresse d'une image : `https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/<personnage>-v<n>/<personnage>/<humeur>.gif`, le nom du personnage en minuscules. Pour Runa : `https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/reflechit.gif`, 85 caractères. Elle respecte 16.4 ; le script le vérifie (17.8).
- Sous un tag, une adresse ne change plus de contenu. Une image corrigée sort sous un nouveau tag, et les packs qui la citent changent d'adresse. Raison : ce que Discord montre quand un fichier change sous la même adresse n'est pas connu (16.2).
- L'adresse se lit depuis la carte (16.8) : le nom du compte GitHub et celui du dépôt sont visibles par qui regarde la carte, pour Victor comme pour tout utilisateur du pack.
- Dépendance de fait : GitHub et Discord tolèrent cet usage sans le garantir. S'il cesse, la carte garde son texte et perd son image (16.2, point 9) ; la correction est de changer d'hébergeur, donc d'adresses.
- Écartés : le dépôt de l'app (règle « aucune image », poids du dépôt, images liées aux versions de l'app) ; jsDelivr, GitHub Pages ou un stockage objet (un tiers ou une configuration de plus, sans besoin constaté).

### 17.8 Contrôles et preuve

- Le script mesure, à chaque montage : cinq fichiers présents, côté, nombre d'images, durée, boucle infinie, nombre de couleurs, poids, forme et longueur de l'adresse finale (règle de 16.4). Un écart fait échouer le montage. Une humeur absente des réglages est un écart, même si un ancien GIF est en place : le contrôle ne dit « conformes » que de GIF tirés des réglages.
- Chaque contrôle est vu échouer une fois avant d'y croire : un GIF trop lourd, une adresse de 257 caractères, une humeur absente.
- Sonde sur Discord, avant le premier tag, depuis une branche du dépôt d'images : le même GIF en cadre 80 et 96. Victor regarde, sur desktop et sur mobile : la taille réelle de l'image, sa netteté, son animation. Le résultat s'écrit ici, et 17.3 est corrigée s'il le faut.
- Résultat de la sonde, 2026-12-23 : `reflechit` en cadre 80 (359 011 octets) et en cadre 96 (469 115 octets), servi depuis la branche `sonde` du dépôt d'images. Sur desktop et sur mobile, l'image est animée et nette dans les deux cadres. Victor retient le cadre 96 : moins zoomé, on voit mieux le contour du personnage. La taille réelle à l'écran n'a pas été mesurée (le même rapport que l'image de base sur le portail des développeurs Discord) : les tailles de planche de 17.5 restent 120, 90 et 60. Le GIF le plus lourd vu passer sur Discord fait donc 469 115 octets ; la limite de 500 Ko de 17.3 est gardée.
- Preuve en vrai, par Victor : Runa ajoutée comme pack dans sa config avec les cinq adresses du tag ; chaque humeur vue sur Discord, sur desktop et sur mobile.
- Preuve faite le 2026-12-23. Le tag `runa-v1` est sur le commit `1401e5e` du dépôt d'images. Les cinq adresses du tag répondent et servent les GIF du tag, comparés octet pour octet. Victor a vu les cinq humeurs sur Discord, sur desktop et sur mobile.
- Aucun test n'est ajouté au dépôt de l'app : son code ne change pas.
- Défauts connus du dépôt d'images, laissés exprès après la relecture finale du 2026-12-23 (deux relecteurs, sécurité et cohérence ; une vague de corrections relue). À traiter avant d'accepter une contribution d'un tiers : `planche.py` suit les liens symboliques sous `planches/`, et `planche.py sprites` supprime ses propres entrées s'il les lit dans `planches/sprites/` ; un `reglages.toml` peut faire afficher des séquences de contrôle au terminal ; `lire_png` accepte un PNG tronqué très court, ou suivi d'un second PNG énorme qui fait gonfler `ffmpeg` en mémoire. Sans urgence : `monter.py --sortie` avec une table `[humeurs]` vide rend « 0 GIF conformes » ; le skill ne nomme pas le README parmi les fichiers à commiter, propose un `git checkout` qui ne rend rien pour un personnage pas encore commité, et compte « une génération » pour un essai là où il faut lire « un lancement d'animation » ; son contrôle des blocs d'un PNG rend « propre » pour un fichier vide ; le README mêle tutoiement et vouvoiement ; la version minimale de `ffmpeg` n'est pas écrite.

### 17.9 Approches

Fabrication des GIF :

- A. L'IA anime, un script monte. Coût : de petites variations du visage à surveiller, des boucles à régler.
- B. Tout à la main : sprite fixe, rebond, clignement, accessoires. Aucune dérive. Coût : pas de vrai geste, et le même travail manuel à chaque nouveau personnage.
- C. Une pose redessinée par l'IA pour chaque humeur, mouvement à la main. Permet de grands changements de pose. Coût : cinq fois plus cher, mouvement pauvre.

Décision de Victor, 2026-12-22 : A. La sonde d'animation la soutient (17.4). C reste un secours pour une humeur dont le geste ne sort pas.

### 17.10 Laissé au constructeur

- Le langage et la forme du script et du fichier de réglages.
- Le nom du skill et l'arborescence du dépôt d'images.
- Le dessin exact de la grille et des accessoires, couleurs comprises, tant que Victor les accepte sur planche.
- Le cadre, 80 ou 96.
- Les consignes d'animation.

## 18. Amendement du 2026-12-23 : Runa livrée avec l'app

Là où elle diverge des sections précédentes, cette section fait foi. Validée par Victor le 2026-12-23. Faite le 2026-12-23, preuve en 18.9.

### 18.1 Intention et périmètre

Demande de Victor : le chantier 3 de 17.1. L'app livre Runa elle-même, pour qu'une installation neuve ait une image sans rien saisir.

Objectifs :

- Une config créée par `install` a Runa pour personnage actif.
- Le menu « Personnage » propose toujours « Runa », même si le fichier n'a pas ce pack.
- `config.toml` reste la seule vérité : la carte ne montre que ce que le fichier dit.

Hors périmètre :

- Un deuxième personnage livré.
- La mise à jour des adresses d'une config existante quand un nouveau tag sort (18.3).
- Le badge `logo` (16.2, point 7).

À ne jamais produire :

- Une image dans le dépôt de l'app, ou un accès réseau du daemon. Le binaire ne porte que des adresses.
- Une config existante modifiée sans un clic de son propriétaire. Une mise à jour de l'app ne change la carte de personne.
- Une adresse du modèle qui vise une branche : seulement un tag, qui n'est jamais déplacé (17.7, 18.3).

### 18.2 Décisions de Victor (2026-12-23)

- Runa est écrite dans la config à l'installation. Une installation existante ne change pas : Runa y est à un clic dans le menu. Écartés : Runa affichée dès que la clé `personnage` manque (toute installation existante sans personnage aurait changé à la mise à jour) ; Runa seulement proposée (une installation neuve serait restée sans image).
- Approche « modèle recopié » (18.7).

### 18.3 Le modèle

Le binaire porte un modèle de pack :

- Nom : `Runa`.
- Cinq clés, une par humeur de 16.3, sans `defaut` : `reflechit`, `construit`, `pilote`, `attend`, `dort`.
- Adresses : `https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/<humeur>.gif`.

Le modèle ne sert qu'à écrire dans `config.toml` (18.4, 18.5). Le daemon ne le lit jamais pour bâtir la carte.

Une image corrigée sort sous un nouveau tag (`runa-v2`) et une nouvelle version de l'app change le modèle. Une config déjà écrite garde ses adresses, qui restent en ligne. Pour suivre le nouveau modèle : choisir « Aucun », retirer le bloc `[personnages."Runa"]` à la main, puis cliquer « Runa ».

L'adresse nomme le compte GitHub qui héberge les images. Elle est publique et part sur Discord, comme toute adresse de pack (16.8).

Un tag git peut techniquement être déplacé : l'immuabilité des adresses tient à une règle de protection des tags `runa-v*` sur le dépôt d'images, qui reste à poser par Victor. Aucune branche du dépôt d'images ne doit porter le nom d'un tag `runa-v<n>` ; la forme `refs/tags/` est à étudier pour `runa-v2`.

### 18.4 Config neuve

`install` crée ce fichier quand `config.toml` n'existe pas :

```toml
# Configuration de discord-rich-claude.
# ID de l'application Discord : Developer Portal > General Information > Application ID.
client_id = ""
inactif_apres_min = 10
masquer_apres_min = 60
rotation_s = 20
personnage = "Runa"

[projets]
# Refusé par défaut : seuls ces dossiers (chemins complets) affichent leur nom.
autorises = []

[personnages."Runa"]
reflechit = "https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/reflechit.gif"
construit = "https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/construit.gif"
pilote = "https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/pilote.gif"
attend = "https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/attend.gif"
dort = "https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/dort.gif"
```

- C'est exactement le texte que rend la réécriture de 16.7 pour ce contenu : la première écriture par le menu ne déplace rien.
- `install` n'écrase jamais une config existante (8) : une installation existante garde la sienne, telle quelle.
- Le message d'installation ne change pas.
- Choix de rédaction : une config absente (retirée à la main) se lit comme aujourd'hui, sans personnage. Le menu coche « Aucun » et propose « Runa ». Une écriture par le menu depuis une config absente ne met pas Runa d'elle-même.
- La « config par défaut » de 15.3 (config absente lue par le menu) reste sans personnage. Elle ne vaut plus le texte de la config neuve.

### 18.5 Menu « Personnage »

Complète 16.6.

```
Personnage ▸   ✓ Aucun
               ──────────
                 Chara
                 Runa
               ──────────
               Ajouter un personnage…
```

- La ligne « Runa » est toujours dans la liste, triée avec les packs du fichier, sans marque. Si le fichier a un pack nommé exactement `Runa`, il n'y a qu'une ligne : celle du fichier. Le cas « aucun pack » de 16.6 n'existe plus.
- Clic sur « Runa », pack `Runa` présent dans le fichier : un choix comme un autre (16.6). C'est le pack du fichier qui sert, même s'il diffère du modèle.
- Clic sur « Runa », pack absent du fichier : une seule écriture ajoute le bloc du modèle et `personnage = "Runa"`. Journal : « personnage changé depuis le menu ». Cela vaut même si le pack a été retiré à la main depuis la construction du menu (exception à 16.6).
- « Aucun » retire la clé `personnage`. Le bloc reste dans le fichier.
- « Ajouter un personnage… » avec le nom `Runa` (comparaison exacte) : « Ce personnage existe déjà. », que le pack soit dans le fichier ou non. Choix de rédaction : un nom que le menu affiche déjà n'est pas libre.
- Un nom qui ne diffère que par la casse (`runa`) est un autre pack, comme en 16.4.
- Config invalide ou en lien symbolique : rien ne change (16.6). Une ligne grisée « config.toml invalide », pas de ligne « Runa ».

### 18.6 Ce qui ne change pas

- La lecture de `config.toml` et les règles de 16.4. `personnage = "Runa"` sans bloc `[personnages."Runa"]` dans le fichier reste une config invalide.
- `sessions`, `carte`, `presence` : la carte se bâtit comme en 16.5.
- 16.7 : un bloc Runa du fichier est gardé par toute réécriture, comme n'importe quel pack. Une édition de projet n'ajoute pas Runa.
- Aucune crate ajoutée, aucun accès réseau, aucune image dans le dépôt.
- Le journal ne cite ni nom de pack ni adresse, Runa comprise.

### 18.7 Approches

- A. Modèle recopié. Le binaire porte un modèle ; `install` et le clic « Runa » le recopient dans le fichier. La lecture de la config ne change pas. Coût : les adresses sont figées dans chaque fichier ; suivre un nouveau tag demande un geste à la main.
- B. Pack virtuel. Runa vit dans le binaire et n'est jamais écrite ; la lecture fusionne binaire et fichier. Un nouveau tag suit la mise à jour de l'app. Coût : la fusion se fait à trois endroits (daemon, menu, relecture avant écriture), le fichier seul ne dit plus ce que montre la carte, et un bloc `Runa` du fichier gagnerait sur le binaire sans le dire.
- C. Texte de config seul, sans ligne de menu. Écartée : une installation existante n'aurait pas Runa à un clic.

Décision de Victor, 2026-12-23 : A.

### 18.8 Documentation

- README, section « Personnages » : Runa est livrée avec l'app ; d'où viennent ses images (dépôt `pixel-gifs`, CC BY 4.0, lien) ; ce que fait la ligne « Runa » ; comment suivre un nouveau modèle (18.3) ; comment s'en passer (« Aucun »). La phrase « Aucun n'est fourni avec l'app » disparaît.
- `CLAUDE.md`, règle « Personnages » : le modèle livré ne porte que des adresses taguées.
- README, étape 3 de l'installation : compléter la config créée sans l'écraser.
- README, section « Ce qui s'affiche » : Runa est l'image d'une config neuve.

### 18.9 Tests et preuve

Les règles de la section 10, de 16.10 et de `CLAUDE.md` valent. Les tests citent les adresses du modèle par `pack_livre()` ou par le texte de 18.4 ; ailleurs, les URL restent factices.

- La config neuve se lit sans erreur : Runa active, une image pour chacune des cinq humeurs, celle du modèle, pas de `defaut`.
- La config neuve, relue puis rendue par la réécriture de 16.7, redonne le même texte.
- Chaque adresse du modèle passe la règle de 16.4 et vise un tag `runa-v<n>`, pas une branche.
- Menu : « Runa » listée quand le fichier n'a aucun pack ; une seule ligne quand le fichier a le pack ; tri de 16.6.
- Clic « Runa », pack absent : le fichier gagne le bloc du modèle et `personnage`. Pack présent et différent du modèle : il est gardé tel quel.
- « Ajouter un personnage… » nommé `Runa` : refusé dans les deux cas.
- Une config sans Runa reste sans Runa après une édition de projet.
- Sans `personnage`, le JSON envoyé à Discord reste celui de 16.10.
- Preuve en vrai, par Victor : choisir « Aucun », retirer son bloc `Runa` à la main, voir la ligne « Runa » ; la cliquer, retrouver le bloc et les cinq adresses dans le fichier, et l'image sur Discord. En option : mettre sa config de côté, lancer `install`, lire la config créée, remettre la sienne.
- Preuve faite le 2026-12-23, avec l'app réinstallée depuis la branche du lot. Victor a choisi « Aucun », retiré son bloc `Runa` à la main, vu la ligne « Runa », l'a cliquée, retrouvé le bloc et `personnage = "Runa"` dans le fichier, et vu l'image sur Discord. Config neuve : sa config mise de côté, `install` a créé un fichier avec `personnage = "Runa"` et le bloc des cinq adresses.

### 18.10 Laissé au constructeur

- L'endroit où vivent le nom et les adresses du modèle.
- La façon de produire le texte de la config neuve (texte fixe ou rendu), tant que les tests de 18.9 tiennent.
- La forme des fonctions de `projets` qui listent et choisissent un personnage.
