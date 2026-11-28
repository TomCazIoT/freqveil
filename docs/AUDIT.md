# Rapport d'audit — `freqveil` 1.0.0 (branche `First_Draft`, commit 82f382f)

> **État au 2026-11-27 :**
> - **Lot A** appliqué (commit `993944c`), avec P0-1. Tests :
>   `tests/cli_safety.rs`.
> - **Lot B** appliqué : format v2 (canaux séparés, Q relatif, paramètres dans
>   l'en-tête, FVTP intérieur supprimé, identifiant FFT), module
>   `src/pipeline.rs` et lecture v1 conservée. Tests :
>   `tests/format_compat.rs` et `src/pipeline.rs`. P1-1 et les points §3.6,
>   §4 et §5 (logique métier dans la CLI) sont résolus. La signature en clair
>   (§2, détectabilité) est conservée volontairement, et documentée.
> - **Lot C** appliqué : traitement limité aux blocs utiles (§3.1). La sortie
>   est construite en `i32`, ce qui porte le pic mémoire d'environ
>   43 octets/échantillon à environ 8 octets/échantillon (§3.2). Les bits ne
>   sont matérialisés que pour le payload (§3.3). La DCT n'est planifiée que
>   sur des préfixes (§3.4). Mesures dans `docs/ALGORITHMS.md`. La lecture WAV
>   (`hound`) est désormais le poste dominant. La méthode FFT, accessible
>   seulement par l'API, traite encore tout le signal.
> - **Lot D** appliqué : `zeroize` (mot de passe, clé, données de la CLI,
>   features `zeroize` d'`aes-gcm`/`argon2`), confirmation du mot de passe à
>   l'encodage, `--message-stdin` borné par la capacité, `thiserror` partout
>   (`TransformError` remplace les `String`), `unsafe_code = "forbid"`, feature
>   `mp3` optionnelle, CI (doctests, Clippy sans features, MSRV, `cargo audit`,
>   cache), `tempfile` et `proptest`. MSRV mesurée : **1.89** et non 1.88
>   (`aes` 0.9.4 l'impose). Tests : `tests/properties.rs`,
>   `tests/cli_input.rs`, tests unitaires de `src/cli.rs`. `cargo audit`
>   (2026-11-28, 1571 avis RustSec) : aucune vulnérabilité sur 81 crates.
> - Non traités dans le lot D : `#![warn(missing_docs)]`, codes de sortie
>   distincts, politique de versions (`clap`, `thiserror` non figés), version
>   de toolchain figée, `cargo deny`, cible `cargo-fuzz`.
> - **Lot E** appliqué : P1-3 résolu. `robustness` mesure la chaîne v2
>   (`measure_pipeline`), sans `unwrap_or_default`, BER `None` quand rien n'est
>   comparé. Délai MP3 compensé par intercorrélation (2209 trames, cas
>   favorable car la référence est utilisée). Test stéréo vers mono sur un vrai
>   signal stéréo. Tableau remesuré dans `docs/ALGORITHMS.md`.
> - Les cinq lots du plan sont appliqués. Restent les points non traités du
>   lot D ci-dessus, la signature `FVTP` en clair (choix de conception) et une
>   passe générale sur la documentation.

## Contexte

Audit demandé : relire README, AGENTS.md, CAHIER_DES_CHARGES.md et `docs/`, puis tout le
code (`src/`, `tests/`, `examples/`, CI), afin de produire un rapport qui rende l'application
plus **stable**, plus **correcte** et plus **efficace**. Méthode : lecture complète du code
(~3 000 lignes Rust) confrontée aux exigences du cahier des charges et aux règles d'AGENTS.md.
Les commandes `cargo` n'ont **pas** été exécutées pendant l'audit (mode lecture seule). Les
constats marqués « analytique » sont démontrés par lecture du code. Chacun est accompagné d'un
test de reproduction à écrire.

**Verdict global :** la base est saine. Modules bien découpés, `thiserror`, allocations bornées
avec `try_reserve_exact`, aucun `unsafe`, primitives cryptographiques reconnues avec AAD,
vecteurs de test connus. En revanche, la chaîne `encode`/`decode` a **trois défauts de
justesse** qui peuvent produire un fichier stéganographié **impossible à décoder**, ou faire
**perdre un fichier existant**. Le format embarqué réel n'est pas documenté et plusieurs documents
contredisent le code. Le passage en « 1.0.0 stabilisée » est prématuré.

Légende : **P0** critique (perte de données / résultat faux), **P1** majeur, **P2** mineur / qualité.

---

## 1. Correction et stabilité

### P0-1 — La capacité compte le dernier bloc partiel, qui ne conserve pas les bits (confirmé par un essai : 4133 échantillons, 495 octets annoncés, extraction en échec CRC)
- `src/steganography/embedding.rs:35-45` et `src/dsp/block.rs:286` (`block_count`, `div_ceil`) :
  un bloc final partiel (complété par des zéros) est compté comme 63 bits utilisables.
- `src/dsp/block.rs:265` : la synthèse ne réécrit que les `r < 64` premiers échantillons de ce bloc.
  À l'extraction, le bloc est de nouveau complété par des zéros, ce qui donne d'autres coefficients.
  Les bits insérés dans ce bloc sont donc **perdus**.
- Conséquence : si un fichier n'a pas une longueur multiple de 64, `analyze` annonce jusqu'à
  ~7 octets de trop. Un `encode` à la limite **réussit** mais le `decode` échoue. Le cahier
  l'interdit (§6 Étape 6 : « n'annonce jamais une capacité supérieure… »).
- Les tests ne le voient pas : toutes les longueurs testées (4096, 8192) sont des multiples de 64.
  Le test `tests/cli_analyze.rs` encode à la limite mais **ne décode pas**.
- Même défaut dans `src/steganography/fft_embedding.rs:29-41`.
- **Correctif :** ne compter que les blocs complets (`sample_count / block_size`) pour la capacité,
  l'insertion et l'extraction. Test : WAV de 4096+37 échantillons, encodage à capacité maximale,
  puis décodage.

### P0-2 — Saturation : un audio fort fait échouer l'encodage, et `--force` a déjà supprimé la sortie
- `src/audio.rs:188-191` : la doc promet un écrêtage (« clamped »). Le code (`:211-215`)
  **renvoie une erreur** `SampleOutOfRange`. Une musique masterisée près de 0 dBFS échoue donc avec un
  message incompréhensible (« sample at index N is outside the range »).
- `src/cli.rs:158-160` : avec `--force`, la sortie est supprimée **avant** l'insertion et
  l'écriture (`:162-169`). Si une erreur survient ensuite, l'ancien fichier est perdu. Si
  `--input` et `--output` désignent le même fichier, **c'est le fichier source qui est perdu**.
- Même problème dans `decode` (`src/cli.rs:203-206`).
- **Correctif :** (a) écrire dans un fichier temporaire du même répertoire, puis faire un `rename`
  atomique, et ne remplacer qu'en cas de succès complet ; (b) refuser `input == output` (comparer les
  chemins canonisés) ; (c) écrêter explicitement, **puis vérifier** (voir P0-3) et, en cas d'échec,
  renvoyer une erreur claire (« signal trop proche de la pleine échelle : réduire le gain de X dB »).

### P0-3 — Aucune vérification après quantification en PCM entier
- `encode` écrit le WAV sans relire le payload. Les arguments de `docs/ALGORITHMS.md` (« erreur ≈ 4 < Q/2 »)
  ne valent qu'en l'absence d'écrêtage. Pour la FFT (non normalisée, `src/dsp/fft.rs:129`),
  l'erreur d'arrondi dans le domaine fréquentiel peut dépasser `Q/2`. Le seul test FFT
  travaille en `f64` et ne repasse pas par du PCM entier.
- **Correctif :** dans `encode`, faire en mémoire `extract(stego_pcm)` et comparer le résultat au
  payload **avant** d'écrire. Le coût est négligeable si l'extraction se limite aux blocs utiles (§3).

### P1-1 — En stéréo, la DCT est appliquée aux échantillons entrelacés L/R
- `src/cli.rs:135` passe `audio.to_f64_samples()` (entrelacé) à `embed`. Un « bloc de 64
  échantillons » contient en réalité 32 trames mélangeant les deux canaux. Les coefficients aigus
  représentent alors l'alternance L/R et non une fréquence. Ce traitement est incohérent du point
  de vue DSP, et contredit la doc (« blocs de 64 échantillons ») ainsi que AGENTS §6
  (« tester les deux canaux »).
- Une conversion stéréo→mono détruit le payload. La mesure « Conversion mono BER 0 » de
  `docs/ALGORITHMS.md` a été obtenue sur un signal **mono**, où cette conversion ne change rien.
- **Correctif :** séparer les canaux et insérer canal par canal, dans un ordre documenté. Cela
  modifie le format, donc la version (voir §4).

### P1-2 — Le décodage d'un fichier sans payload renvoie un message trompeur
- `src/steganography/embedding.rs:128-154` lit la longueur (sur 32 bits) **avant** de vérifier la
  signature. Sur un WAV ordinaire, on obtient en général « embedded payload is truncated » au lieu
  de « aucun payload détecté » (exigence du cahier, `decode`).
- **Correctif :** décoder les 12 octets d'en-tête et valider signature, version et algorithme,
  puis seulement la longueur. Dans la CLI, traduire l'erreur en « aucun payload freqveil trouvé ».

### P1-3 — Le module `robustness` convertit silencieusement les erreurs en valeurs par défaut
- `src/robustness.rs:197` et `:220` utilisent `unwrap_or_default()`, ce que AGENTS §4 interdit
  explicitement. Une erreur d'extraction devient « 0 bit comparé » ou « BER 1,0 ».
- Les résultats publiés sont suspects : **trois mesures identiques à 0,3992** (volume ×2, MP3 128 et
  MP3 64 kbps). Avec un volume ×2, `round(2q)` est toujours pair, donc tous les bits extraits valent 0.
  Le BER vaut alors exactement la proportion de bits à 1 du payload. Pour le MP3, la même valeur
  indique probablement une extraction dégénérée : délai de l'encodeur non compensé, ou erreur
  d'écrêtage dans `src/mp3.rs:111`.
- **Correctif :** propager les erreurs, comparer le BER au hasard (0,5), compenser le délai MP3 ou
  le documenter, puis remesurer et corriger le tableau de `docs/ALGORITHMS.md`.

### P1-4 — L'ordre des opérations de `encode` est coûteux et désagréable pour l'utilisateur
- `src/cli.rs:122-143` : le fichier `--file` est lu entièrement sans limite de taille, le mot de
  passe est demandé, puis Argon2 est exécuté (19 Mio, environ 0,1 à 0,5 s), et seulement ensuite
  la capacité est vérifiée.
- **Correctif :** calculer le besoin à l'avance
  (`len + 16 + 72 + 16` octets), vérifier la capacité et `fs::metadata(file).len()` **avant** de
  demander le mot de passe et de chiffrer.

### P2 — Autres défauts
- `src/analysis.rs:90-96` : un SNR égal à `0.0` quand l'original est silencieux, et une différence
  de niveau à `0.0` quand un RMS est nul, sont des valeurs inventées. Utiliser `-inf` ou `None`, puis
  afficher « n/a ».
- `src/steganography/fft_embedding.rs` réutilise `PayloadAlgorithm::BlockDct` (id 0). Le format
  attribue donc à la FFT l'identifiant de la DCT.
- `decode` crée le fichier extrait avec les permissions par défaut (0644). Sous Unix, utiliser 0600
  pour des données secrètes. Utiliser aussi `create_new` pour supprimer la course entre
  `exists()` et `fs::write`.
- `read_password` (`src/cli.rs:319-325`) lit toute l'entrée standard sans limite de taille.

---

## 2. Sécurité

| Priorité | Constat | Recommandation |
|---|---|---|
| P1 | Les clés ne sont pas effacées de la mémoire : `password: String`, `key_bytes: [u8;32]` (`src/crypto.rs:121-136`) | Crate `zeroize` (`Zeroizing<String>`, `Zeroizing<[u8;32]>`), et activer la fonctionnalité `zeroize` d'`aes-gcm` et `argon2` |
| P1 | Pas de confirmation du mot de passe à l'encodage : une faute de frappe rend les données irrécupérables | Demander une seconde saisie avec `--password-prompt` lors de l'`encode` |
| P1 | Le message transmis par `--message` reste visible dans `ps` et dans l'historique du shell, alors que le cahier l'interdit pour le mot de passe | Ajouter `--message-stdin` ; afficher un avertissement dans l'aide de `--message` |
| P1 | Présence détectable : la signature `FVTP` en clair est le premier champ inséré, suivie de l'en-tête `FVCR` et des paramètres Argon2 en clair. Toute personne qui lit la parité QIM des premiers coefficients AC peut **confirmer** la présence de données, le CRC-32 faisant office d'oracle | Le documenter dans SECURITY.md dès maintenant. Pour une v2 : supprimer la signature en clair, dériver par HKDF (`hkdf`, primitive standard) une clé de blanchiment et de permutation des positions, et fixer les paramètres Argon2 par version de format |
| P2 | Un message d'erreur cryptographique peu clair : « AES-256-GCM operation failed » | « mot de passe incorrect ou données altérées », sans distinguer les deux cas (conforme à AGENTS §5) |
| P2 | Le payload interne `FVTP` (16 octets et un CRC) est redondant, puisque GCM authentifie déjà le contenu | Le supprimer dans la v2, ou y placer des métadonnées utiles (type texte/fichier, nom assaini) |
| P2 | `cargo audit` et `cargo deny` n'ont jamais été lancés (SECURITY.md le reconnaît) | Les ajouter à la CI |

---

## 3. Efficacité et mémoire

1. **Ne traiter que les blocs utiles (gain le plus important).** `embed` analyse et resynthétise
   **tout** le fichier, et `extract_bits` (`embedding.rs:106-126`) extrait tous les bits du fichier.
   Pour 5 min de stéréo à 44,1 kHz (environ 26 M échantillons, 414 000 blocs), un message de 1 Kio
   n'utilise qu'une vingtaine de blocs. Il suffit de transformer
   `ceil(bits/63)` blocs et de recopier le reste tel quel. Au décodage, lire 3 blocs pour l'en-tête,
   puis les blocs nécessaires. Le gain attendu dépasse ×1000 en temps et en mémoire sur les longs
   fichiers ; il reste à **mesurer** avec `examples/dsp_bench.rs`.
2. **Pic mémoire ≈ 40 octets par échantillon** : `i32`, copie `f64`, spectre, sortie, poids, puis
   `i32` de nouveau. Pour 128 M échantillons, la limite de 512 Mio annoncée correspond en réalité à
   **environ 5 Gio**. Travailler bloc par bloc depuis `&[i32]` (voir point 1) réduit le pic à environ
   12 octets par échantillon. Il faut aussi corriger la limite annoncée dans le README.
3. **Les bits sont stockés dans un `Vec<u8>` à raison d'un octet par bit**
   (`bits.rs`) : les itérer à la volée.
4. `BlockDct::new` (et donc la planification `rustdct`) est construit 3 fois par `encode`
   (`embedding_capacity`, `embed`, et `BlockDct::new` dans `analyze`). Calculer la capacité sans
   planifier la DCT.
5. **QIM : choisir le point du réseau le plus proche.** `embedding.rs:79-85` fait toujours
   `q + 1`, ce qui biaise vers le haut et donne une erreur maximale de 1,5 Q. Choisir `q ± 1` selon
   le signe du résidu ramène l'erreur maximale à **Q** et supprime le biais. Ce changement est
   **compatible avec le décodeur actuel**, car la parité est inchangée. Même correctif dans
   `fft_embedding.rs:80-85`.
6. Un pas `Q = 16` en valeur absolue n'a pas le même effet selon la profondeur : il est énorme en
   8 bits (le test 8 bits utilise une amplitude de 50) et négligeable en 24 ou 32 bits. Exprimer Q
   relativement à la pleine échelle et **le stocker dans l'en-tête** (le cahier §5 exige les
   « paramètres nécessaires à l'extraction »).

---

## 4. Format embarqué et versionnement

- Le format réellement inséré est **`FVTP(alg=0) { FVCR { FVTP(alg=0) { données } } }`**, soit
  104 octets de surcharge. `docs/FORMAT.md` ne décrit **pas** cette imbrication et affirme encore
  « aucune insertion… n'est encore implémentée ».
- L'en-tête ne contient ni la taille de bloc, ni Q, ni l'ordre des canaux. Les corrections P0-1 et
  P1-1, ainsi que la normalisation de Q, modifient la disposition des bits. Il faut donc passer
  le **format à la v2** et garder la lecture de la v1 si des fichiers existent déjà.
- Il n'existe pas de vrai test de compatibilité : `tests/regression.rs` ré-encode puis décode au
  lieu de relire un **fichier de référence figé**. Ajouter un WAV de référence v1 de petite
  taille (généré une fois, déposé dans `tests/fixtures/`, avec son mot de passe de test) et
  vérifier qu'il se décode toujours.

---

## 5. Architecture et qualité du code

- **La logique métier est dans la CLI** : `src/cli.rs` assemble lui-même le payload, le
  chiffrement, l'insertion et le calcul de capacité nette, avec les constantes `72` et `16` en dur
  (`:227-228`). Cela enfreint AGENTS §3. Créer un module `pipeline` dans la bibliothèque, avec
  `encode_payload(audio, data, password, params) -> PcmAudio`, `decode_payload(...)` et
  `net_capacity(...)`. `encode` et `analyze` s'appuieraient alors sur **la même fonction**, ce qui
  garantit leur cohérence, et on pourrait tester le pipeline sans lancer de processus.
- **Duplication** : `fft_embedding.rs` reprend presque à l'identique `embedding.rs` (même enum
  d'erreur, même `decode_payload_from_bits`, même comptage des blocs), et `fft.rs` réimplémente
  `block_count`. Factoriser (un trait `CoefficientCarrier`, ou des fonctions communes).
- **Erreurs hétérogènes** : `analysis` et `mp3` implémentent `Display` à la main, et `robustness`
  utilise des `String`. Passer à `thiserror` partout. La CLI renvoie toujours le code de sortie 1 :
  documenter les codes (1 erreur d'usage ou d'E/S, 2 clap, voire un code distinct pour
  « payload absent » ou « authentification »).
- Ajouter `#![forbid(unsafe_code)]` dans `lib.rs` et `main.rs`, ainsi que `#![warn(missing_docs)]`
  pour l'API publique.
- `src/steganography/mod.rs:3-6` affirme encore « Encryption … introduced in a later step ».

---

## 6. Tests

Manques par rapport à AGENTS §7 et au cahier §12 :
- longueurs **non multiples de 64** (P0-1) ; encodage **puis décodage** à capacité maximale ;
- encodage et décodage en CLI sur du **stéréo**, du 24 et du 32 bits ; audio **à pleine échelle** (P0-2) ;
- altération du WAV stéganographié (inversion d'un coefficient) détectée en CLI ;
- WAV sans payload : vérifier le message d'erreur ;
- `--force` avec `input == output` : la source doit être conservée ;
- fichier de référence v1 (§4) ;
- tests par propriétés (`proptest`, en dépendance de dev) pour `TestPayload::decode`, `bits`,
  `crypto::decrypt` ; une cible `cargo-fuzz` pour le décodage du payload et la lecture WAV ;
- **les doctests ne sont pas exécutés** : `cargo test --all-targets` les exclut. Ajouter
  `cargo test --doc` à la CI (`src/dsp/mod.rs` contient un exemple) ;
- les tests écrivent dans `temp_dir()` avec un nettoyage manuel, si bien qu'un test qui panique
  laisse des fichiers. Utiliser `tempfile` (dépendance de dev).

---

## 7. Dépendances, chaîne d'outils, CI

- `rust-toolchain.toml` utilise `stable` sans version fixe, et `Cargo.toml` n'a pas de
  `rust-version`. Or le code utilise `as_chunks` (Rust 1.88) et `is_multiple_of` (Rust 1.87).
  Déclarer `rust-version = "1.88"` et figer la version de la toolchain, pour qu'une nouvelle lint
  Clippy ne casse pas la CI à l'improviste.
- Les versions sont incohérentes : la plupart sont figées avec `=`, mais `clap = "4.5"` et
  `thiserror = "2.0"` ne le sont pas. Choisir une politique (le `Cargo.lock` suffit pour un binaire)
  et la documenter.
- `rusty_mp3` est une crate peu répandue, utile uniquement au laboratoire de robustesse. La placer
  derrière une fonctionnalité Cargo optionnelle `mp3` réduit la surface d'exposition et le temps de
  compilation de la CLI.
- CI : ajouter `cargo test --doc`, `cargo audit` (ou `cargo deny check`), un job MSRV et
  `Swatinem/rust-cache`.
- Profil release : ajouter `lto = "thin"` et `codegen-units = 1` **après mesure**.

---

## 8. Documentation : contradictions avec le code

| Fichier | Affirmation fausse ou dépassée |
|---|---|
| README.md:108-109 | « Le conteneur n'est pas encore relié au payload ni à la stéganographie » |
| README.md:66 | « existentes » (faute) ; la limite de 512 Mio est trompeuse (§3.2) |
| docs/SECURITY.md:64-66 | « pas encore relié… Aucun mot de passe n'est demandé » |
| docs/FORMAT.md:5-9 | « Aucune insertion… n'est encore implémentée » ; l'imbrication réelle n'est pas décrite |
| docs/ARCHITECTURE.md:7,20 | annonce « six modules » mais en liste sept ; « analyse non reliée à la CLI » alors que `compare` existe |
| docs/ALGORITHMS.md:169-193 | mesures de robustesse douteuses (P1-3), « mono » mesuré sur un signal mono |
| src/audio.rs:188-191 | la doc annonce « clamped » alors que le code renvoie une erreur |
| CHANGELOG.md | « 1.0.0 stabilisée » alors que le format n'a pas de paramètres et contient P0-1 |

Le `analyze` affiche « practical capacity » égale à la capacité nette, sans mesure réelle, et deux
lignes « format overhead: 16 bytes » ambiguës. Le cahier §8 demande de distinguer les capacités
théorique, pratique et nette.

---

## 9. Plan de remédiation proposé (par lots)

**Lot A — Correction critique, sans changement de format** (P0-2, P0-3, P1-2, P1-4, QIM au plus
proche, docs)
- Écriture atomique dans un fichier temporaire suivie d'un `rename`, refus de `input == output`,
  `create_new` et permissions 0600 pour `decode`. Fichiers : `src/cli.rs`, `src/audio.rs`.
- Vérification de l'extraction en mémoire avant écriture ; écrêtage explicite et message clair.
- Signature validée avant la longueur ; message « aucun payload ».
- Contrôle de la capacité avant le mot de passe et avant Argon2.
- QIM `q ± 1` au plus proche (`embedding.rs`, `fft_embedding.rs`), compatible avec le décodeur v1.
- Corrections documentaires du §8.

**Lot B — Format v2** (P0-1, P1-1, §4, §3.6, et la sécurité si on le souhaite)
- Uniquement des blocs complets, séparation des canaux, Q relatif stocké dans l'en-tête,
  identifiant d'algorithme distinct pour la FFT, suppression du FVTP interne. Lecture de la v1
  conservée. Fichiers : `src/steganography/*`, `docs/FORMAT.md`, `docs/ALGORITHMS.md`.
- Nouveau module `src/pipeline.rs`, utilisé par `encode`, `decode` et `analyze`.

**Lot C — Performance** (§3.1 à 3.4) : traitement limité aux blocs utiles, travail direct depuis
`&[i32]`, mesures avant/après avec `examples/dsp_bench.rs`.

**Lot D — Durcissement** : `zeroize`, confirmation du mot de passe, `--message-stdin`, `thiserror`
partout, `forbid(unsafe_code)`, fonctionnalité `mp3` optionnelle, CI (doctests, audit, MSRV),
`tempfile`, `proptest`, fichier de référence.

**Lot E — Robustesse** : corriger `robustness.rs` (P1-3), compenser le délai MP3, ajouter un test
de stéréo vers mono sur un signal stéréo, remesurer et republier le tableau.

## Vérification (pour chaque lot)

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets && cargo test --doc
cargo build --release
cargo run --release --example robustness   # lot E
```
Scénarios manuels : WAV de 4096+37 échantillons encodé à capacité maximale puis décodé ; WAV
stéréo 24 bits ; WAV à pleine échelle ; `encode --force` avec `-i x.wav -o x.wav`, la source devant
rester intacte ; `decode` sur un WAV vierge, avec le message « aucun payload ».

