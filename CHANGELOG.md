# Journal des modifications

Les changements notables du projet sont consignés ici.

## [Non publié]

### Robustesse (lot E de l'audit)

- `robustness::measure_pipeline` remplace `measure_dct` : il mesure la vraie
  chaîne v2 (chiffrement, cadre, QIM par canal) au lieu de l'API v1.
- Plus aucune erreur convertie en valeur par défaut : un échec d'encodage est
  propagé (`RobustnessError`), un échec de transformation ou d'extraction est
  consigné, et le BER vaut `None` (« n/a ») quand aucun bit n'est comparé, au
  lieu de 1,0.
- Résultats enrichis : échantillons saturés, délai compensé, bits embarqués,
  erreur de décodage.
- Les transformations saturent au lieu d'échouer, et comptent les
  échantillons écrêtés. `mp3::mp3_roundtrip` renvoie `(PcmAudio, clipped)`.
- Compensation du délai MP3 par intercorrélation
  (`robustness::align_to_reference`) : 2209 trames mesurées avec `rusty_mp3`.
  Le BER MP3 128 kbps mono passe de 0,3992 (artefact) à 0,03-0,05.
- Nouveau `pipeline::extract_v2_bits` (bits bruts du cadre, pour la mesure).
- L'exemple `robustness` mesure un signal mono et un vrai signal stéréo, et
  ajoute la conversion stéréo. Le tableau de `docs/ALGORITHMS.md` est remesuré
  (5 essais) : la conversion stéréo vers mono détruit le payload v2.

### Durcissement (lot D de l'audit)

- Effacement mémoire avec `zeroize` : mot de passe, clé dérivée et données de
  la CLI dans des tampons `Zeroizing` ; features `zeroize` d'`aes-gcm` et
  `argon2` activées. La clé n'est plus recopiée dans un `Key` intermédiaire.
  Limites dans `docs/SECURITY.md`.
- `encode --password-prompt` demande une confirmation et s'arrête sans rien
  écrire si les deux saisies diffèrent.
- Nouvelle option `encode --message-stdin` : données lues sur l'entrée standard,
  octet pour octet, bornées par la capacité (refus, jamais de troncature).
  Exige `--password-prompt`. L'aide de `--message` signale sa visibilité dans
  `ps`.
- Une source de données manquante ou multiple est maintenant refusée par `clap`
  (code de sortie 2, au lieu de 1).
- Les drapeaux de mot de passe sont vérifiés avant la lecture du WAV.
- `--password-stdin` : sémantique inchangée (sauts de ligne `\n` puis `\r`
  finaux retirés), désormais testée.
- `thiserror` pour `AnalysisError`, `Mp3CodecError` et la nouvelle
  `TransformError` (robustesse), qui remplace les erreurs `String`.
- Code `unsafe` interdit dans tout le crate (`[lints.rust] unsafe_code =
  "forbid"`).
- Feature Cargo `mp3` optionnelle (désactivée par défaut) : `freqveil::mp3`,
  `Transform::Mp3` et `rusty_mp3` ne sont compilés qu'à la demande.
- `rust-version = "1.89"` : minimum mesuré, imposé par `aes` 0.9.4 (le code
  seul demande 1.88).
- CI : Clippy avec et sans features, tests `--all-features`, tests de
  documentation, job MSRV 1.89, `cargo audit`, cache `Swatinem/rust-cache`.
- Tests : répertoires `tempfile` au lieu de `temp_dir()` avec nettoyage manuel ;
  tests par propriétés `proptest` (`tests/properties.rs`) ; tests CLI des
  sources de données (`tests/cli_input.rs`) ; tests unitaires de la CLI.
- Dépendances ajoutées : `zeroize` ; en développement `tempfile` et `proptest`
  (sans les features `fork` et `timeout`).

### Performance (lot C de l'audit)

- `encode` ne transforme plus que les blocs qui portent le payload ; les autres
  échantillons sont copiés au bit près. La sortie est construite directement
  en `i32`, sans copie `f64` complète du signal.
- `decode` et `steganography::extract` lisent l'en-tête, puis seulement les
  blocs du payload annoncé.
- Mesure sur un WAV stéréo de 5 min : `encode` passe de 3,1 s à 0,8 s et de
  1 140 Mio à 206 Mio ; `decode` passe de 1,1 s à 0,5 s et de 432 Mio à 124 Mio.
- Nouvel exemple `pipeline_bench`.

### Format embarqué version 2 (lot B de l'audit)

- `encode` écrit le format v2 ; `decode` lit les versions 2 et 1.
- Canaux traités séparément : la DCT ne mélange plus les échantillons L/R
  entrelacés. Les blocs alternent entre canaux (bloc 0 L, bloc 0 R, ...).
- Pas QIM relatif à la pleine échelle : `Q = max(16, 2^(bits-12))`, soit 16 en
  16 bits et 4096 en 24 bits. Un fichier v2 en 24 bits survit à une conversion
  en 16 bits.
- En-tête v2 de 16 octets : transformée, taille de bloc, pas relatif,
  disposition des canaux. Le décodeur refuse des paramètres incompatibles.
- Suppression du payload `FVTP` intérieur, redondant avec GCM. La surcharge
  passe de 104 à 92 octets, et la capacité nette augmente de 12 octets.
- Nouveau module de bibliothèque `freqveil::pipeline`, partagé par
  `encode`, `decode` et `analyze`.
- Identifiant d'algorithme `1` (`BlockFft`) pour la méthode FFT.
- Fichiers de référence figés v1 et v2 (`tests/fixtures/`) et test de
  compatibilité `tests/format_compat.rs`.

### Corrections de l'audit (lot A)

Corrections issues de l'audit (`docs/AUDIT.md`, lot A), sans changement du
format v1.

- Correction : la capacité ne compte plus le dernier bloc partiel, qui ne
  pouvait pas transporter de bits. `analyze` annonçait jusqu'à 7 octets de trop,
  et un encodage à la limite produisait un fichier indécodable.
- Correction : un échec d'`encode` ou de `decode` avec `--force` ne supprime plus
  la sortie existante. L'écriture passe par un fichier temporaire mis en place
  après succès. `--output` identique à `--input` est refusé.
- `encode` vérifie l'extraction depuis les échantillons PCM entiers avant
  d'écrire. Un signal écrêté produit un message explicite avec la réduction de
  niveau à appliquer.
- `encode` contrôle la capacité avant de lire le fichier, de demander le mot de
  passe et d'exécuter Argon2.
- `decode` détecte l'absence de payload (signature validée avant la longueur)
  avant de demander le mot de passe, et crée le fichier extrait en mode `0600`
  sous Unix.
- QIM : le coefficient est déplacé vers le voisin de bonne parité le plus
  proche. La distorsion maximale passe de 1,5 Q à Q, sans biais. Le
  changement est compatible avec le décodeur.
- Message de déchiffrement clarifié : « wrong password or corrupted data ».
- `PcmAudio::from_f64_samples_saturating` ajouté ; la documentation de
  `from_f64_samples` correspond désormais à son comportement (erreur hors
  plage), et la spec est validée avant le calcul de plage.
- Le mot de passe lu sur l'entrée standard est limité à 4096 octets.
- Documentation corrigée : README, FORMAT (imbrication réelle des couches),
  SECURITY (présence détectable), ARCHITECTURE, ALGORITHMS (mesures refaites).

## [1.0.0] - Version stabilisée

- CLI avec `encode`, `decode`, `analyze` et `compare`.
- Lecture et écriture de WAV PCM entier mono/stéréo en 8, 16, 24 et 32 bits.
- DCT orthonormée et transformée par blocs avec fenêtre rectangulaire ou
  sinus.
- Transformée de Fourier par blocs expérimentale.
- Payload de test versionné `FVTP` avec CRC-32.
- Insertion et extraction QIM dans les coefficients DCT ou FFT.
- Conteneur chiffré Argon2id/AES-256-GCM avec paramètres bornés.
- Analyse de capacité brute, nette et en octets/KiB.
- Comparaison de signaux avec MSE, SNR, différence de niveau et erreur
  maximale.
- Suite de robustesse synthétique et étude MP3 via `rusty_mp3`.
- Documentation de l'architecture, des algorithmes, du format et de la
  sécurité.

## [0.1.0] - Initialisation

- Création du socle Cargo pour `freqveil`.
- Ajout de l'aide et de l'option de version.
- Ajout des tests CLI et des contrôles CI.
- Aucun traitement audio ou stéganographique n'est encore fourni.
