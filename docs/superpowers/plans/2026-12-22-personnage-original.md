# Personnage original (Runa) — plan d'implémentation

> **Pour les agents :** sous-skill requise : superpowers:subagent-driven-development (recommandée) ou superpowers:executing-plans, tâche par tâche. Les étapes utilisent des cases à cocher (`- [x]`).

**But :** livrer Runa, le mage original, en cinq GIF (un par humeur), fabriqués par un script rejouable, rangés dans le dépôt public `pixel-gifs`, avec un skill pour créer d'autres personnages.

**Architecture :** un dépôt à part, `../pixel-gifs` (voisin du dépôt de l'app). PixelLab dessine le sprite et anime chaque geste ; un script Python sans dépendance lit les images, dessine la grille de combat, pose sprite et accessoires, et confie à `ffmpeg` l'agrandissement et l'écriture du GIF. Le même script mesure chaque GIF et échoue au moindre écart. Le dépôt de l'app ne reçoit que de la documentation.

**Pile :** Python 3.14 (bibliothèque standard seule : `tomllib`, `unittest`, `subprocess`), ffmpeg et ffprobe 9.0.2, serveur MCP PixelLab (appelé par l'agent, jamais par le script).

**Spec :** `docs/superpowers/specs/2026-09-18-discord-rich-claude-design.md`, section 17 (elle fait foi), avec 16.2, 16.3 et 16.4.

## Contraintes globales

- Format d'un GIF (17.3) : cadre carré de 80 ou 96 pixels, agrandi × 8 au plus proche voisin (640 ou 768), 16 images, 8 images par seconde, boucle infinie de 2 s, fond opaque, 64 couleurs au plus sans tramage, 500 000 octets au plus. Fichiers `<humeur>.gif`, humeurs `reflechit`, `construit`, `pilote`, `attend`, `dort`.
- Adresse (17.7) : `https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/<personnage>-v<n>/<personnage>/<humeur>.gif`, personnage en minuscules. Règle de 16.4 : commence par `https://` suivi d'une lettre ou d'un chiffre ASCII, pas de `@` avant le premier `/`, `?` ou `#`, 256 caractères au plus, caractères de `!` à `~` seulement.
- Jamais : un personnage, emblème, sprite, police ou capture repris d'un jeu ; une image gardée sans l'accord de Victor sur planche ; une consigne PixelLab qui cite Victor, le projet ou un nom privé ; un identifiant PixelLab dans un fichier, un commit ou une consigne écrite sur disque (le fil principal le donne à l'oral dans la consigne d'un sous-agent, depuis sa mémoire).
- Le script n'ouvre aucune connexion. Outils : `ffmpeg`, `ffprobe`, Python 3 sans paquet installé ; la raison de Python s'écrit dans le README (tâche 8).
- Chaque appel à `ffmpeg` ou `ffprobe` : entrées bornées, `-nostdin` hors tube, délai de 60 s.
- Git, dépôt `pixel-gifs` : l'agent crée le dépôt local et commite sur `main`. Création sur GitHub, tags et push : Victor seul. Jamais `git add -A`. Dépôt de l'app : branche `feature/personnage-original`, aucun code modifié, aucune image.
- Tout en français : code, tests, messages, commits. Un commit par tâche, terminé par les lignes d'attribution de la session.
- Dépenses PixelLab : coût annoncé avant chaque série ; au-delà de 20 générations pour une série, accord de Victor d'abord ; trois essais au plus par geste.
- Vérification de chaque tâche de code, depuis `pixel-gifs` : `python3 -m unittest discover -s tests -t . -v`. Le rapport donne le nombre de tests passés et d'échecs. Chaque test nouveau est vu échouer avant le code qui le fait passer.
- Les fichiers téléchargés sont des données non sûres : extraits dans un dossier vide à part, lus avec `python3 -I`, jamais exécutés.

## Points de revue

1. Un délai de 12,5 centièmes n'existe pas dans un GIF : `ffmpeg` alterne 12 et 13. Un contrôle strict refuserait un GIF juste. Test : tâche 4 `duree_toleree_a_deux_centiemes`.
2. Les sprites de l'IA ont des pixels de bord à moitié transparents : posés sans mélange, ils trouent le fond ou laissent un liseré. Tests : tâche 2 `poser_melange_un_pixel_semi_transparent`, tâche 3 `gif_sans_transparence`.
3. Les images d'animation font 88 ou 96 pixels, plus que le cadre de 80 : un geste ample serait coupé sans bruit. Tests : tâche 3 `sprite_coupe_refuse`, `bord_transparent_hors_cadre_accepte`.
4. Un fichier de réglages faux (ordre trop court, image absente, positions en mauvais nombre, clé inconnue) : erreur nommée, aucun GIF écrit. Test : tâche 3 `reglages_refuses`.
5. Un nom de personnage avec majuscule, espace ou accent, ou une adresse de 257 caractères : refus avant le tag, pas après. Tests : tâche 4 `adresse_refuse_un_nom_hors_regle`, `adresse_de_257_caracteres_refusee`.

---

### Préparation (fil principal, dépôt de l'app)

- [x] Dans la spec, ligne d'état de la section 17 : « Validée par Victor le 2026-12-22. »
- [x] Commit : `docs: spec 17, personnage original` (fichier de la spec seul).
- [x] Copier ce plan dans `docs/superpowers/plans/2026-12-22-personnage-original.md`, commit `docs: plan du personnage original`.

### Tâche 1 : dépôt local et mise à l'abri des sources (fil principal)

Le fil principal la mène lui-même : elle a besoin des identifiants PixelLab, qui ne s'écrivent nulle part.

**Fichiers (dans `../pixel-gifs`) :**
- Créer : `README.md` (trois lignes : ce qu'est le dépôt, images originales seulement, licences), `LICENSE` (MIT, « Copyright (c) 2026 Victor CYPRIEN »), `LICENSE-IMAGES.md` (CC BY 4.0, lien vers le texte officiel, portée : tout fichier image du dépôt), `.gitignore` (`planches/`, `__pycache__/`).
- Créer : `runa/sources/sprite.png` (64 × 64), `runa/sources/animations/<geste>/00.png` à `08.png` pour `reflechit`, `construit`, `dort` (9 images de 88 × 88 chacune).

- [x] `git init -b main ../pixel-gifs`.
- [x] Télécharger l'archive du personnage retenu dans un dossier vide du scratchpad, l'extraire, copier les seules images utiles. L'animation `attend` écartée par Victor n'est pas copiée.
- [x] Vérifier : `ffprobe` donne 64 × 64 pour le sprite et 88 × 88 pour chacune des 27 images ; aucun autre fichier que ceux listés.
- [x] Commit : `chore: dépôt, licences, sources de Runa`.

### Tâche 2 : images et décor

**Fichiers :**
- Créer : `outils/pixgif/__init__.py`, `outils/pixgif/format.py`, `outils/pixgif/images.py`, `outils/pixgif/decor.py`
- Tests : `tests/__init__.py` (ajoute `outils/` à `sys.path`), `tests/test_images.py`, `tests/test_decor.py`

**Interfaces produites :**
- `format.py` : `HUMEURS = ("reflechit", "construit", "pilote", "attend", "dort")`, `IMAGES = 16`, `CADENCE = 8`, `ECHELLE = 8`, `CADRES = (80, 96)`, `COULEURS_MAX = 64`, `OCTETS_MAX = 500_000`, `COMPTE = "VictorCyprien"`, `DEPOT = "pixel-gifs"`.
- `images.py` : `Image(largeur: int, hauteur: int, rgba: bytes)` (dataclass figée, lignes de haut en bas) ; `unie(largeur, hauteur, couleur: tuple[int, int, int, int]) -> Image` ; `pixel(image, x, y) -> tuple[int, int, int, int]` ; `lire_png(chemin: Path) -> Image` (par `ffmpeg -f rawvideo -pix_fmt rgba`) ; `ecrire_png(image: Image, chemin: Path) -> None` ; `poser(fond: Image, calque: Image, x: int, y: int) -> Image` (alpha par-dessus, ce qui dépasse du fond est ignoré) ; `opaque_hors(calque: Image, x: int, y: int, largeur: int, hauteur: int) -> bool` (vrai si un pixel d'alpha non nul tombe hors du cadre).
- `decor.py` : `PAS = 16`, `FOND = (0, 0, 0, 255)`, `CLAIR = (0x6A, 0x1F, 0x8F, 255)`, `SOMBRE = (0x2C, 0x0D, 0x3D, 255)` ; `grille(cote: int, n: int) -> Image`.

- [x] **Étape 1 : tests rouges.**

```python
# test_decor.py
def test_la_boucle_est_sans_raccord(self):
    self.assertEqual(grille(96, 16), grille(96, 0))
    self.assertNotEqual(grille(96, 1), grille(96, 0))
def test_trois_couleurs_seulement(self):
    g = grille(80, 5)
    self.assertEqual({pixel(g, x, y) for x in range(80) for y in range(80)}, {FOND, CLAIR, SOMBRE})
def test_les_deux_grilles_vont_en_sens_inverse(self):
    self.assertEqual(pixel(grille(96, 0), 0, 3), CLAIR)    # trait clair en x = n
    self.assertEqual(pixel(grille(96, 2), 2, 3), CLAIR)
    self.assertEqual(pixel(grille(96, 0), 8, 3), SOMBRE)   # trait sombre en x = 8 - n
    self.assertEqual(pixel(grille(96, 2), 6, 3), SOMBRE)
def test_le_clair_passe_devant_le_sombre(self):
    self.assertEqual(pixel(grille(96, 4), 4, 3), CLAIR)    # les deux traits en x = 4
def test_cote_hors_pas_refuse(self):
    with self.assertRaises(ValueError): grille(88, 0)

# test_images.py
def test_poser_melange_un_pixel_semi_transparent(self):
    r = poser(unie(1, 1, (0, 0, 0, 255)), unie(1, 1, (255, 255, 255, 128)), 0, 0)
    self.assertEqual(pixel(r, 0, 0), (128, 128, 128, 255))
def test_poser_ignore_ce_qui_depasse(self):
    r = poser(unie(2, 2, (0, 0, 0, 255)), unie(2, 2, (9, 9, 9, 255)), 1, 1)
    self.assertEqual(pixel(r, 1, 1), (9, 9, 9, 255)); self.assertEqual(pixel(r, 0, 0), (0, 0, 0, 255))
def test_opaque_hors(self):
    self.assertTrue(opaque_hors(unie(4, 4, (1, 1, 1, 255)), -1, 0, 4, 4))
    self.assertFalse(opaque_hors(unie(4, 4, (1, 1, 1, 0)), -1, 0, 4, 4))
def test_aller_retour_png(self):   # ecrire_png puis lire_png, dans tempfile, image 3 × 2 à pixels distincts
def test_lire_png_d_un_fichier_absent_leve(self):   # FileNotFoundError, sans attendre le délai
```

- [x] **Étape 2 :** lancer la suite, voir chaque test échouer (module absent).
- [x] **Étape 3 :** écrire `format.py`, `images.py`, `decor.py`. Grille : un pixel est clair si `(x - n) % 16 == 0` ou `(y - n) % 16 == 0` ; sombre si `(x + n - 8) % 16 == 0` ou `(y + n - 8) % 16 == 0` ; le clair l'emporte.
- [x] **Étape 4 :** suite verte, nombres notés.
- [x] **Étape 5 :** commit `feat: images et grille de combat`.

### Tâche 3 : réglages et montage

**Fichiers :**
- Créer : `outils/pixgif/reglages.py`, `outils/pixgif/montage.py`, `outils/monter.py`
- Tests : `tests/aides.py` (fabrique un personnage d'essai dans `tempfile` : images unies de 8 × 8 et de 88 × 88, accessoire de 2 × 2), `tests/test_reglages.py`, `tests/test_montage.py`

**Interfaces :**
- Consomme : `Image`, `lire_png`, `poser`, `opaque_hors`, `grille`, constantes de `format.py`.
- Produit, `reglages.py` : `Accessoire(images: tuple[str, ...], tenue: int, positions: tuple[tuple[int, int], ...], devant: tuple[bool, ...])`, `Humeur(animation: str, ordre: tuple[int, ...], sprite: tuple[int, int], accessoires: tuple[Accessoire, ...])`, `Reglages(version: int, cadre: int, humeurs: dict[str, Humeur])`, `ErreurReglages(ValueError)`, `charger(dossier: Path) -> Reglages` (lit `<dossier>/reglages.toml`, vérifie aussi que les fichiers cités existent ; `positions` et `devant` sont étendus à 16 entrées).
- Produit, `montage.py` : `ErreurMontage(ValueError)`, `composer(dossier: Path, reglages: Reglages, humeur: str, cadre: int | None = None) -> list[Image]`, `ecrire_gif(images: list[Image], chemin: Path) -> None`, `lire_gif(chemin: Path) -> list[Image]`.
- Produit, `monter.py` : `python3 outils/monter.py <personnage> [--humeur H]... [--cadre 80|96] [--sortie DOSSIER]`. Sans `--sortie`, écrit `<personnage>/<humeur>.gif`.

Forme de `reglages.toml` :

```toml
version = 1
cadre = 96

[humeurs.reflechit]
animation = "reflechit"                                  # runa/sources/animations/reflechit/
ordre = [0, 1, 2, 3, 4, 5, 6, 7, 8, 7, 6, 5, 4, 3, 2, 1]  # 16 numéros d'images sources
sprite = [4, 4]                                          # coin haut gauche de l'image source dans le cadre

[[humeurs.reflechit.accessoires]]
images = ["rune-0", "rune-1"]   # runa/accessoires/<nom>.png, joués en cycle
tenue = 4                       # images de sortie par image d'accessoire
positions = [[44, 2]]           # 1 position, ou 16
devant = true                   # 1 booléen, ou 16
```

Messages de `ErreurReglages`, au caractère près : `version doit être un entier d'au moins 1` ; `cadre doit valoir 80 ou 96` ; `clé inconnue : <clé>` ; `humeur inconnue : <clé>` ; `<humeur> : ordre doit compter 16 images` ; `<humeur> : image <n> absente de l'animation` ; `<humeur> : accessoire introuvable : <nom>` ; `<humeur> : positions doit compter 1 ou 16 entrées` ; `<humeur> : devant doit être un booléen ou 16 booléens` ; `<humeur> : tenue doit être un entier d'au moins 1`.

- [x] **Étape 1 : tests rouges.**

```python
# test_reglages.py
def test_reglages_valides_etendus(self):      # 1 position et devant = true deviennent 16 entrées
def test_reglages_refuses(self):              # un sous-test par message ci-dessus, message comparé en entier

# test_montage.py
def test_seize_images_au_cadre(self):
    images = composer(d, r, "reflechit")
    self.assertEqual(len(images), 16); self.assertEqual((images[0].largeur, images[0].hauteur), (96, 96))
def test_l_ordre_choisit_l_image_source(self):   # sources de couleurs distinctes, ordre inversé : couleur attendue au centre de chaque image
def test_accessoire_derriere_puis_devant(self):  # devant = [False] * 8 + [True] * 8, accessoire sous le sprite : caché 8 images, visible 8
def test_cycle_d_accessoire(self):               # tenue = 4, deux images : indices 0,0,0,0,1,1,1,1,0,…
def test_sprite_coupe_refuse(self):
    with self.assertRaisesRegex(ErreurMontage, "^reflechit : sprite coupé par le cadre, image 3$"): composer(d, r, "reflechit", cadre=80)
def test_bord_transparent_hors_cadre_accepte(self):  # image de 88 × 88, opaque au centre seulement, cadre 80, sprite = [-4, -4]
def test_gif_fidele_au_pixel(self):
    ecrire_gif(images, chemin); lues = lire_gif(chemin)
    self.assertEqual(len(lues), 16); self.assertEqual(lues[0].largeur, 768)
    self.assertEqual(pixel(lues[5], 8 * x + 3, 8 * y + 3), pixel(images[5], x, y))   # pour quelques (x, y)
def test_gif_sans_transparence(self):            # tout pixel décodé a un alpha de 255
def test_meme_entree_meme_gif(self):             # deux montages, lire_gif des deux : listes égales
def test_reglages_faux_n_ecrit_rien(self):       # monter.py sur des réglages refusés : code 1, dossier de sortie vide
```

- [x] **Étape 2 :** voir chaque test échouer.
- [x] **Étape 3 :** écrire les trois fichiers. Pile d'une image `i` : `grille(cadre, i)`, accessoires à `devant[i]` faux, image source `ordre[i]` posée en `sprite`, accessoires à `devant[i]` vrai. Image d'accessoire : `images[(i // tenue) % len(images)]`. GIF : images brutes envoyées à `ffmpeg` par son entrée standard (`-f rawvideo -pix_fmt rgba -s CxC -r 8 -i -`), filtre `scale=iw*8:ih*8:flags=neighbor,split[a][b];[a]palettegen=max_colors=64:stats_mode=full:reserve_transparent=0[p];[b][p]paletteuse=dither=none`, sortie `-loop 0`.
- [x] **Étape 4 :** suite verte, nombres notés.
- [x] **Étape 5 :** commit `feat: réglages et montage des GIF`.

### Tâche 4 : contrôles et adresse

**Fichiers :**
- Créer : `outils/pixgif/controles.py`
- Modifier : `outils/monter.py` (contrôle après montage, code de sortie)
- Tests : `tests/test_controles.py`

**Interfaces :**
- Consomme : `lire_gif`, `ecrire_gif`, `Reglages`, constantes de `format.py`.
- Produit : `Mesure(cote: int, images: int, duree_cs: int, boucle_infinie: bool, couleurs: int, octets: int)` ; `mesurer(chemin: Path) -> Mesure` (délais et boucle lus dans les octets du GIF : extensions de contrôle graphique et bloc `NETSCAPE2.0` ; couleurs comptées sur les images décodées) ; `ecarts(humeur: str, mesure: Mesure, cadre: int, octets_max: int = OCTETS_MAX) -> list[str]` ; `adresse(personnage: str, version: int, humeur: str) -> str` (lève `ValueError` si le personnage ne suit pas `[a-z0-9-]+`, si la version est sous 1, si l'humeur est inconnue) ; `adresse_valide(url: str) -> bool` ; `controler(dossier: Path, reglages: Reglages, humeurs: tuple[str, ...] = HUMEURS) -> list[str]`.
- `monter.py` : après le montage, imprime chaque écart sur une ligne et sort en 1 ; sans écart, imprime `<n> GIF conformes` et sort en 0. Avec `--sortie` ou `--humeur`, seules les humeurs montées sont contrôlées.

Messages d'écart, au caractère près : `<humeur>.gif absent` ; `<humeur> : côté <n>, attendu <m>` ; `<humeur> : <n> images, attendu 16` ; `<humeur> : durée <n> cs, attendu 200` ; `<humeur> : boucle finie` ; `<humeur> : <n> couleurs, 64 au plus` ; `<humeur> : <n> octets, <max> au plus` (500000 par défaut) ; `<humeur> : adresse invalide`.

- [x] **Étape 1 : tests rouges.**

```python
def test_gif_conforme_sans_ecart(self):
    m = mesurer(gif)   # produit par ecrire_gif, cadre 96
    self.assertEqual((m.cote, m.images, m.boucle_infinie), (768, 16, True)); self.assertLessEqual(m.couleurs, 64)
    self.assertEqual(ecarts("dort", m, 96), [])
def test_duree_toleree_a_deux_centiemes(self):
    self.assertEqual(ecarts("dort", replace(m, duree_cs=198), 96), [])
    self.assertEqual(ecarts("dort", replace(m, duree_cs=197), 96), ["dort : durée 197 cs, attendu 200"])
def test_chaque_ecart_a_son_message(self):   # côté, images, boucle finie, 65 couleurs, 500001 octets : un sous-test chacun, par replace(m, …)
def test_gif_trop_lourd_vu_echouer(self):
    self.assertEqual(ecarts("dort", m, 96, octets_max=10), [f"dort : {m.octets} octets, 10 au plus"])
def test_boucle_finie_lue_dans_le_fichier(self):   # même GIF réécrit par ffmpeg avec -loop 1 : boucle_infinie faux
def test_adresse_de_runa(self):
    self.assertEqual(adresse("runa", 1, "reflechit"), "https://raw.githubusercontent.com/VictorCyprien/pixel-gifs/runa-v1/runa/reflechit.gif")
def test_adresse_refuse_un_nom_hors_regle(self):   # "Runa", "ru na", "rûna", "", version 0, humeur "defaut" : ValueError chacun
def test_adresse_de_257_caracteres_refusee(self):
    base = "https://exemple.org/"; self.assertTrue(adresse_valide(base + "a" * (256 - len(base)))); self.assertFalse(adresse_valide(base + "a" * (257 - len(base))))
def test_regle_de_16_4(self):   # refus : "http://a.b/x", "https:///x", "https://u@a.b/x", "https://a.b/é", "https://a.b/x y" ; accepté : "https://a.b/x@y"
def test_humeur_absente_vue_echouer(self):   # dossier à quatre GIF : controler rend ["pilote.gif absent"]
def test_monter_sort_en_1_sur_un_ecart(self):   # sous-processus, réglages d'essai à quatre humeurs
```

- [x] **Étape 2 :** voir chaque test échouer.
- [x] **Étape 3 :** écrire `controles.py`, brancher `monter.py`.
- [x] **Étape 4 :** suite verte, nombres notés.
- [x] **Étape 5 :** commit `feat: contrôles des GIF et de l'adresse`.

### Tâche 5 : accessoires en cartes de pixels

Un accessoire se dessine dans un fichier texte, relisible et comparable ; le PNG que lit le montage en est tiré.

**Fichiers :**
- Créer : `outils/pixgif/cartes.py`, `outils/dessiner.py`
- Tests : `tests/test_cartes.py`

**Interfaces :**
- Consomme : `Image`, `ecrire_png`, `lire_png`.
- Produit : `ErreurCarte(ValueError)`, `lire_carte(texte: str) -> Image` ; `python3 outils/dessiner.py <carte.txt>...` écrit `<carte>.png` à côté de chaque carte.

Forme d'une carte : des lignes de légende `<symbole> = #RRGGBB` ou `<symbole> = transparent`, une ligne vide, puis le dessin, un symbole par pixel. Messages : `ligne <n> : largeur inégale` ; `symbole inconnu : <c>` ; `légende invalide : <ligne>` ; `dessin vide`.

- [x] **Étape 1 : tests rouges.** `test_carte_lue` (carte 3 × 2, deux couleurs et du transparent : chaque pixel comparé) ; `test_cartes_refusees` (un sous-test par message) ; `test_dessiner_ecrit_le_png` (sous-processus dans `tempfile`, `lire_png` égal à `lire_carte`) ; `test_chaque_png_d_accessoire_suit_sa_carte` (pour chaque `*/accessoires/*.txt` du dépôt : le PNG voisin existe et lui est égal ; passe à vide tant qu'aucun accessoire n'existe).
- [x] **Étape 2 :** voir chaque test échouer. **Étape 3 :** écrire. **Étape 4 :** suite verte, nombres notés.
- [x] **Étape 5 :** commit `feat: accessoires dessinés en cartes de pixels`.

### Tâche 6 : planches

**Fichiers :**
- Créer : `outils/pixgif/planches.py`, `outils/planche.py`
- Tests : `tests/test_planches.py`

**Interfaces :**
- Consomme : `lire_png`, `ecrire_gif`, `Reglages`.
- Produit : `page(titre: str, note: str, vignettes: list[Vignette], tailles: tuple[int, ...]) -> str` avec `Vignette(nom: str, legende: str, source: str)` ; trois commandes, qui écrivent sous `planches/` et impriment le chemin de la page : `python3 outils/planche.py sprites <png>...` ; `python3 outils/planche.py animations <personnage>` (une vignette par dossier de `sources/animations/`, jouée depuis un GIF d'aperçu écrit dans `planches/`) ; `python3 outils/planche.py finale <personnage>` (les GIF du personnage). Option commune `--tailles 120,90,60` (valeur par défaut).

Chaque vignette montre l'image en grand, pixels nets (`image-rendering: pixelated`), une carte à la façon de Discord sur fond sombre, puis l'image à chaque taille demandée, lissée, sur fond sombre et sur fond clair. Aucune ressource chargée depuis le réseau.

- [x] **Étape 1 : tests rouges.** `test_page_cite_chaque_image_a_chaque_taille` (pour 2 vignettes et `(120, 60)` : chaque `source` paraît, avec `width="120"` et `width="60"`) ; `test_page_sans_ressource_distante` (ni `http://` ni `https://` dans la page) ; `test_legende_echappee` (une légende `<b>` sort en `&lt;b&gt;`) ; `test_finale_ecrit_sous_planches` (sous-processus sur le personnage d'essai : le chemin imprimé est sous `planches/`, le fichier existe) ; `test_planches_ignorees_par_git` (`.gitignore` contient la ligne `planches/`).
- [x] **Étape 2 :** voir chaque test échouer. **Étape 3 :** écrire. **Étape 4 :** suite verte, nombres notés.
- [x] **Étape 5 :** commit `feat: planches de choix`.

### Tâche 7 : Runa, les cinq GIF (fil principal, avec Victor)

Tâche d'art, pas de sous-agent : chaque image passe sous l'œil de Victor (17.1). Questions par AskUserQuestion, planche ouverte avant chaque question.

**Fichiers :**
- Créer : `runa/sources/animations/pilote/`, `runa/sources/animations/attend/` (et tout geste refait), `runa/accessoires/<nom>.txt` et `.png`, `runa/reglages.toml`, `runa/consignes.md`, `runa/<humeur>.gif` × 5

- [x] Planche `animations runa` : Victor juge `reflechit`, `construit`, `dort`.
- [x] Annoncer le coût, puis générer `pilote` (bâton levé, bras tendu) et `attend` (regarde devant lui, se balance ; consigne écrite, pas le modèle « respiration »), et refaire tout geste refusé. Vue de face, 8 images. Trois essais au plus par geste, puis proposer le secours C à Victor.
- [x] Ranger les images acceptées ; écrire `consignes.md` : pour chaque geste, la consigne, le mode, le nombre d'essais, ce qui a raté. Aucun identifiant PixelLab.
- [x] Dessiner les accessoires en cartes : rune orange (4 images pour la rotation), étincelles, familier, « ? », « Zzz ». Les traits font 2 pixels au moins.
- [x] Choisir le cadre : 80 si `monter.py runa --cadre 80` passe sans « sprite coupé », sinon 96. Écrire `reglages.toml` (aller-retour pour un geste qui ne revient pas à sa pose).
- [x] `python3 outils/monter.py runa` : sortie attendue `5 GIF conformes`, code 0.
- [x] Planche `finale runa` : Victor accepte ou corrige chaque scène. Un accessoire illisible à la plus petite taille est grossi ou retiré.
- [x] Suite complète verte (dont `test_chaque_png_d_accessoire_suit_sa_carte`), nombres notés. Commit `feat: Runa, cinq humeurs`.

### Tâche 8 : README et licences

**Fichiers :**
- Modifier : `README.md`
- Tests : `tests/test_readme.py`

Contenu, dans cet ordre : ce qu'est le dépôt (images originales seulement) ; Runa, ses cinq GIF et leurs adresses sous `runa-v1` ; l'exemple de pack à coller dans `config.toml` de l'app (forme de 16.4, nom `Runa`, les cinq clés) ; refaire les GIF (`python3 outils/monter.py runa`) et lancer les tests ; outils requis et la raison de Python (tests, lecture du TOML et des octets du GIF, sans paquet à installer) ; licences (images CC BY 4.0, code MIT) ; origine des images (générées avec PixelLab, puis montées par le script) et la limite de leurs conditions : pas d'entraînement d'un autre modèle sans leur accord écrit ; règle des tags (`<personnage>-v<n>`, une adresse taguée ne change plus).

- [x] **Étape 1 : tests rouges.** `test_adresses_du_readme_sont_celles_du_script` (les cinq `adresse("runa", 1, h)` paraissent telles quelles) ; `test_pack_d_exemple_valide` (le bloc TOML du README se lit avec `tomllib` : `personnage == "Runa"`, cinq clés, chaque valeur passe `adresse_valide`) ; `test_readme_sans_identifiant_pixellab` (aucun motif d'UUID dans `README.md` ni dans `runa/consignes.md`).
- [x] **Étape 2 :** voir échouer. **Étape 3 :** écrire le README. **Étape 4 :** suite verte, nombres notés.
- [x] **Étape 5 :** commit `docs: README, adresses et licences`.

### Tâche 9 : skill `creer-personnage`

**Sous-skill requise : superpowers:writing-skills.**

**Fichiers :**
- Créer : `.claude/skills/creer-personnage/SKILL.md`

Contenu exigé par 17.6 : le déroulé (description, candidats, choix sur planche, animations, réglages, accessoires, montage, planche finale, contrôle, commit) avec les commandes des tâches 3 à 6 ; l'arrêt avant le tag et le push ; les règles de 17.1 ; la règle de dépense ; les constats de 17.4 ; un renvoi à `runa/consignes.md` comme exemple ; les deux prérequis (serveur MCP PixelLab, `ffmpeg`), avec l'arrêt s'il en manque un ; ce que le skill ne fait pas (modifier l'app, écrire dans `config.toml`, pousser).

- [x] Essai sans le skill d'abord (writing-skills) : un sous-agent neuf reçoit « refais le montage de Runa depuis les fichiers du dépôt, sans rien générer » ; noter où il bute.
- [x] Écrire le skill.
- [x] Essai à froid avec le skill : un sous-agent neuf, même consigne, dans une copie du dépôt sans les GIF. Réussite : `5 GIF conformes`, et `lire_gif` de ses GIF égal à celui des GIF commités, sans aucun appel à PixelLab. Ce qui le fait buter est corrigé, puis l'essai est rejoué.
- [x] Commit `feat: skill creer-personnage`.

### Tâche 10 : sonde sur Discord, tag, preuve (Victor)

- [x] Fil principal : `python3 outils/monter.py runa --humeur reflechit --cadre 80 --sortie sonde/80` puis `--cadre 96 --sortie sonde/96`, sur une branche locale `sonde` ; commit.
- [x] Victor : crée `VictorCyprien/pixel-gifs` sur GitHub, pousse `main` et `sonde`.
- [x] Victor : ajoute les deux adresses de la branche `sonde` comme personnages par le menu, regarde sur desktop et sur mobile. Réponses par AskUserQuestion : taille de l'image à l'écran, netteté, animation, cadre préféré.
- [x] Fil principal : écrire le résultat dans la spec (17.8, et 17.3 si une valeur change), corriger `cadre` et les tailles par défaut des planches, remonter s'il le faut ; commits dans les deux dépôts.
- [x] Victor : tag `runa-v1` sur `main`, push du tag.
- [x] Preuve en vrai, par Victor : pack `Runa` dans sa config avec les cinq adresses du tag ; chaque humeur vue sur Discord, desktop et mobile.
- [x] Fil principal : cocher ce plan, noter la preuve dans la spec.

---

## Après les tâches

- Relecture finale de `pixel-gifs` : deux relecteurs `opus` (sécurité : sous-processus, chemins, données téléchargées ; cohérence avec la section 17), puis une vague de corrections.
- Chantier 3, design à part : le pack Runa intégré au binaire de l'app.
- Supprimer chez PixelLab les candidats écartés : seulement si Victor le demande.

## Exécution proposée

Sous-agents (`sonnet`) pour les tâches 2, 3, 4, 5, 6, 8 et 9, une relecture (`sonnet`) après chacune. Fil principal pour la préparation et les tâches 1, 7 et 10, qui demandent PixelLab ou l'œil de Victor.

## Exécution

Faite le 2026-12-23, tâche par tâche, avec une relecture après chaque tâche de sous-agent. Écarts au plan :

- La relecture finale (deux relecteurs, sécurité et cohérence) et sa vague de corrections sont passées avant la tâche 10 : le push sur un dépôt public ne s'efface pas.
- Runa est en cadre 96, choisi par Victor après la sonde ; le plan prévoyait 80 si les gestes y tenaient. `pilote` a été allégé par son ordre d'images pour rester sous 500 000 octets.
- Les messages de commit du dépôt d'images ne portent pas de lien de session (décision de Victor avant le premier push).
- Un écart de contrôle de plus que prévu : `<humeur> : absente des réglages`.
- État final du dépôt d'images : 18 commits sur `main`, 85 tests, tag `runa-v1` sur `1401e5e`. Les défauts connus laissés exprès sont listés dans la spec, 17.8.
