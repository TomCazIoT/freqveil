# AGENTS.md --- Règles de développement de `freqveil`

Ce document définit les règles à suivre par tout développeur humain ou
agent IA qui contribue au projet. En cas de doute, privilégier la
correction, la sécurité, la simplicité et la maintenabilité plutôt que
la vitesse d'implémentation.

## 1. Mission et principes

`freqveil` est un outil Rust en ligne de commande consacré à
l'expérimentation en stéganographie audio. Il doit permettre de
dissimuler des données dans un signal audio, de les extraire, d'analyser
la capacité disponible et d'évaluer la qualité et la robustesse du
résultat.

Principes non négociables :

-   **Correctness first** : ne jamais sacrifier la justesse du
    traitement du signal ou de la cryptographie pour gagner du temps.
-   **Sécurité par conception** : utiliser des primitives
    cryptographiques reconnues, sans implémenter soi-même un algorithme
    cryptographique.
-   **Mesures honnêtes** : distinguer les valeurs mesurées, estimées et
    théoriques. Ne jamais afficher une qualité ou une capacité inventée.
-   **Rust idiomatique** : code explicite, typé, sûr et simple à
    maintenir.
-   **Reproductibilité** : les tests et benchmarks doivent pouvoir être
    relancés avec des paramètres documentés.
-   **Documentation synchronisée** : toute modification fonctionnelle ou
    de comportement doit mettre à jour la documentation et les exemples
    concernés.

## 2. Environnement et qualité du code

-   Utiliser une version stable de Rust, fixée par `rust-toolchain.toml`
    lorsque le projet en aura besoin.
-   Déclarer l'édition Rust explicitement dans `Cargo.toml`.
-   Respecter `rustfmt` : exécuter `cargo fmt --all -- --check`.
-   Respecter Clippy : exécuter
    `cargo clippy --all-targets --all-features -- -D warnings`.
-   Le code de production ne doit pas contenir de `unwrap()` ou
    `expect()` sauf justification locale solide (invariant démontré,
    code impossible à atteindre autrement). Préférer `Result` et `?`.
-   Éviter `unsafe`. Toute utilisation doit être exceptionnelle, isolée,
    commentée, justifiée et couverte par des tests.
-   Éviter les abstractions prématurées, les macros complexes et les
    dépendances inutiles.
-   Ne pas désactiver un avertissement Clippy à l'échelle du projet pour
    masquer un problème. Toute exception doit être locale et expliquée.
-   Éviter les conversions numériques implicites ou non contrôlées ;
    vérifier les débordements, tailles, indices et allocations.
-   Utiliser des noms explicites. Les commentaires expliquent le
    *pourquoi*, pas simplement le code ligne par ligne.
-   Garder les fonctions courtes et concentrées sur une responsabilité.
    Extraire les calculs purs du code d'entrée/sortie.

## 3. Architecture et séparation des responsabilités

Conserver une séparation nette entre :

-   **CLI** : parsing des arguments, aide, codes de sortie et
    présentation des résultats.
-   **Domaine** : modèles, paramètres, erreurs et règles métier.
-   **Audio** : lecture, décodage, représentation PCM et écriture.
-   **DSP** : fenêtrage, FFT/DCT, sélection des coefficients et
    reconstruction.
-   **Stéganographie** : encodage, extraction, synchronisation,
    redondance et capacité.
-   **Cryptographie** : dérivation de clé, chiffrement authentifié et
    format du payload.
-   **Analyse** : estimation de capacité, mesures de qualité et tests de
    robustesse.

Règles :

-   La logique métier ne doit pas dépendre de `clap` ni du format de
    sortie terminal.
-   Les modules DSP doivent être testables sur des tableaux
    d'échantillons en mémoire, sans fichiers.
-   Les fonctions d'encodage et de décodage doivent partager une
    définition documentée du format embarqué.
-   Les paramètres d'un algorithme doivent être explicites et regroupés
    dans des structures dédiées.
-   Éviter les dépendances circulaires entre modules.
-   Ne pas mélanger le décodage MP3, le traitement PCM et l'algorithme
    de stéganographie dans une seule fonction.

## 4. Gestion des erreurs

-   Définir des erreurs de domaine explicites ; utiliser `thiserror` si
    cela simplifie leur définition.
-   Ajouter du contexte aux erreurs d'entrée/sortie, de format audio, de
    capacité insuffisante, de mot de passe invalide et de payload
    corrompu.
-   Ne jamais transformer silencieusement une erreur en valeur par
    défaut.
-   Ne pas révéler de secret, de clé, de mot de passe ou de contenu
    sensible dans les logs.
-   Les erreurs destinées à l'utilisateur doivent être compréhensibles
    et indiquer une action corrective lorsque c'est possible.
-   Utiliser des codes de sortie non nuls en cas d'échec.

## 5. Sécurité cryptographique

-   Utiliser **AES-256-GCM** via une bibliothèque Rust reconnue
    (`aes-gcm` ou alternative maintenue et auditée).
-   Dériver la clé depuis le mot de passe avec **Argon2id** (`argon2`).
-   Générer un sel et un nonce avec un générateur cryptographiquement
    sûr (`getrandom` ou l'API sûre d'une crate maintenue).
-   Ne jamais réutiliser un nonce avec la même clé AES-GCM.
-   Stocker dans l'en-tête les paramètres nécessaires à la dérivation
    (version, sel, paramètres Argon2id, nonce), sans stocker le mot de
    passe ni la clé.
-   Authentifier les métadonnées critiques comme données associées (AAD)
    lorsque le format le permet.
-   Vérifier les limites et valider les paramètres de dérivation lus
    depuis un fichier avant de consommer des ressources.
-   Ne pas inventer de chiffrement, de KDF, de générateur aléatoire ou
    de mécanisme d'authentification.
-   Utiliser des vecteurs de test connus pour vérifier l'intégration
    AES-GCM et Argon2id.
-   Le message d'erreur de déchiffrement ne doit pas distinguer
    inutilement un mauvais mot de passe d'une altération du contenu.
-   Documenter les limites : la stéganographie ne remplace pas le
    chiffrement ; le chiffrement ne rend pas la présence des données
    invisible.
-   Ne pas promettre une sécurité absolue ni une résistance universelle
    à l'analyse stéganographique.

## 6. Traitement du signal et stéganographie

-   Documenter précisément la convention de chaque transformée : taille
    de fenêtre, recouvrement, fenêtre d'analyse, normalisation, ordre
    des coefficients et transformée inverse.
-   Pour chaque algorithme (FFT, DCT, QIM...), préciser ce qui est
    réellement implémenté et les hypothèses associées.
-   Distinguer une composante inaudible d'une composante simplement peu
    perceptible : une fréquence inaudible n'est pas automatiquement
    stable ni robuste.
-   Ne jamais supposer que les fréquences très hautes survivront à un
    encodage MP3/AAC ou à un traitement audio.
-   Commencer les expérimentations sur WAV PCM. Ajouter les formats avec
    pertes seulement après validation du chemin PCM.
-   Vérifier les propriétés de reconstruction (normalisation,
    recouvrement-addition, latence, longueur de sortie).
-   Tester les deux canaux stéréo, le mono, les fréquences
    d'échantillonnage et profondeurs de quantification prises en charge.
-   Définir un format de payload avec au minimum une signature/version,
    la longueur, les paramètres d'algorithme et les données protégées.
-   Définir comment le décodeur retrouve la synchronisation et la
    position des bits.
-   Prévoir une détection claire de capacité insuffisante ; ne jamais
    tronquer silencieusement un payload.
-   Les estimations de capacité doivent préciser les hypothèses,
    l'algorithme, le profil qualité/robustesse et la surcharge du
    format.

## 7. Tests : exigences minimales

Chaque fonctionnalité doit être accompagnée de tests adaptés.

### Tests unitaires

-   Transformées : aller-retour, dimensions, valeurs limites et signaux
    simples.
-   Fenêtrage : longueur, recouvrement et reconstruction.
-   Encodage/extraction : payload vide, petit, limite et trop grand.
-   Crypto : vecteurs connus, mauvais mot de passe, données altérées,
    nonce/sel et paramètres invalides.
-   Format embarqué : versions inconnues, en-têtes tronqués, longueurs
    incohérentes et données corrompues.
-   Capacité : calculs déterministes et cohérence entre capacité
    annoncée et encodage effectif.

### Tests d'intégration

-   Encoder puis extraire un message texte.
-   Encoder puis extraire un fichier binaire.
-   Vérifier qu'un mot de passe incorrect échoue proprement.
-   Vérifier qu'une modification du payload chiffré est détectée.
-   Vérifier qu'un payload trop volumineux est refusé avant écriture du
    fichier final.
-   Vérifier les cas mono/stéréo et les formats audio pris en charge.

### Tests de robustesse

Construire progressivement une matrice de transformations :
rééchantillonnage, changement de volume, conversion PCM, compression
MP3/AAC, bruit, recadrage et conversion mono/stéréo. Mesurer le taux
d'erreur binaire et le taux de récupération. Ne pas annoncer une
robustesse si elle n'a pas été mesurée.

### Commandes de validation

Avant chaque livraison :

``` bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
cargo build --release
```

Ajouter les tests de documentation avec `cargo test --doc` si des
exemples Rust sont présents.

## 8. Documentation obligatoire

Maintenir à jour :

-   `README.md` : présentation, installation, exemples rapides, limites
    connues.
-   `docs/ARCHITECTURE.md` : modules, flux de données et décisions
    structurantes.
-   `docs/FORMAT.md` : format binaire embarqué, versionnement et
    compatibilité.
-   `docs/ALGORITHMS.md` : description mathématique et paramètres des
    algorithmes.
-   `docs/SECURITY.md` : modèle de menace, cryptographie, limites et
    recommandations.
-   `CHANGELOG.md` : changements notables par version.
-   `CONTRIBUTING.md` : workflow de contribution et commandes qualité.

Règles de documentation :

-   Toute nouvelle commande CLI doit être ajoutée au README et à l'aide
    générée par `clap`.
-   Toute option, valeur par défaut ou code de sortie modifié doit être
    documenté.
-   Toute modification du format embarqué doit mettre à jour
    `FORMAT.md`, les tests de compatibilité et le numéro de version du
    format si nécessaire.
-   Toute modification d'algorithme doit mettre à jour `ALGORITHMS.md`,
    les hypothèses de capacité et les résultats de tests pertinents.
-   Toute modification de sécurité doit mettre à jour `SECURITY.md`.
-   Les exemples doivent être exécutables ou clairement identifiés comme
    pseudocode.
-   Ne jamais documenter une fonctionnalité qui n'existe pas encore
    comme si elle était disponible.

## 9. Dépendances et chaîne d'approvisionnement

-   Préférer les crates populaires, maintenues, documentées et de
    périmètre réduit.
-   Vérifier la licence, la maintenance, les avis de sécurité et les
    dépendances transitives avant d'ajouter une crate.
-   Justifier toute nouvelle dépendance dans la revue de code ou une
    décision d'architecture.
-   Éviter les versions flottantes non maîtrisées ; committer
    `Cargo.lock` pour l'application CLI.
-   Lancer périodiquement `cargo audit` et, si pertinent, `cargo deny`.
-   Ne pas mettre à jour toutes les dépendances aveuglément : lire les
    changements, compiler, tester et documenter les incompatibilités.
-   Ne jamais committer de secrets, fichiers audio privés, mots de passe
    ou clés.

## 10. Performance et mémoire

-   Mesurer avant d'optimiser.
-   Ajouter des benchmarks reproductibles pour les opérations DSP
    coûteuses.
-   Éviter les copies de buffers inutiles et les allocations répétées
    dans les boucles de traitement.
-   Vérifier les tailles de fichiers, durées et allocations avant de
    charger des données en mémoire.
-   Prévoir un traitement par blocs si les fichiers volumineux le
    nécessitent.
-   Toute optimisation doit conserver les tests de correction et les
    mesures de qualité audio.

## 11. CLI et expérience utilisateur

-   Garder une interface Unix classique : commandes courtes, options
    explicites, sortie lisible et codes de sortie fiables.
-   Prévoir `--help` et `--version`.
-   Envoyer les diagnostics et la progression sur stderr ; réserver
    stdout aux résultats exploitables (par exemple le texte extrait ou
    une sortie JSON).
-   Ajouter un mode `--json` pour les résultats d'analyse lorsque le
    schéma sera stabilisé.
-   Ne jamais afficher de mot de passe ou de clé.
-   Ne pas écraser un fichier existant sans demande explicite
    (`--force`).
-   Éviter les sorties qui présentent des estimations comme des
    garanties.
-   Les commandes doivent fonctionner sans accès réseau.

## 12. Workflow de développement

Pour chaque tâche :

1.  Lire les modules, tests et documents concernés avant de modifier le
    code.
2.  Reformuler le comportement attendu et les critères d'acceptation.
3.  Proposer une modification limitée et cohérente.
4.  Implémenter le plus petit incrément fonctionnel.
5.  Ajouter ou adapter les tests.
6.  Exécuter formatage, Clippy, tests et compilation.
7.  Mettre à jour la documentation et le changelog si nécessaire.
8.  Examiner le diff (`git diff`) et vérifier qu'aucun fichier
    temporaire ou secret n'est inclus.
9.  Résumer les changements, les validations exécutées et les limites
    restantes.

Ne pas prétendre qu'une commande a réussi si elle n'a pas été exécutée.
Signaler explicitement les tests non lancés et les raisons.

## 13. Définition de « terminé »

Une tâche n'est terminée que si :

-   le comportement demandé est implémenté ;
-   les erreurs et cas limites sont traités ;
-   les tests pertinents passent ;
-   `fmt` et Clippy passent ;
-   la documentation concernée est à jour ;
-   les limitations et hypothèses sont explicites ;
-   le diff est propre et aucun secret n'est présent.
