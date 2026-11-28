# Cahier des charges --- `freqveil`

**Version du document :** 1.0\
**Statut :** cadrage initial\
**Type de produit :** outil expérimental en ligne de commande\
**Langage :** Rust\
**Langue de l'interface :** anglais ou français à décider ;
documentation initiale en français

## 1. Vision du projet

`freqveil` est un outil CLI permettant de dissimuler des données
dans un fichier audio à l'aide de techniques de stéganographie
fréquentielle, puis de les extraire. Les données sont chiffrées avant
dissimulation afin que leur contenu reste confidentiel même si leur
présence est découverte.

Le projet a également une vocation pédagogique et expérimentale :
comparer plusieurs méthodes, mesurer la capacité de dissimulation,
évaluer la dégradation sonore et tester la résistance aux
transformations audio.

Aucune interface graphique n'est prévue. L'outil doit rester simple,
scriptable et utilisable depuis un terminal.

## 2. Objectifs

### Objectifs fonctionnels

-   Cacher un message texte ou un fichier binaire dans un fichier audio.
-   Chiffrer le payload avant son insertion.
-   Extraire et déchiffrer le payload avec le bon mot de passe.
-   Analyser un fichier pour estimer la capacité disponible.
-   Comparer un fichier original et un fichier modifié.
-   Comparer plusieurs algorithmes et profils de dissimulation.
-   Tester la robustesse après différentes transformations audio.

### Objectifs techniques et pédagogiques

-   Développer en Rust stable et idiomatique.
-   Comprendre et mettre en œuvre les transformées fréquentielles.
-   Séparer clairement audio, DSP, stéganographie, cryptographie et CLI.
-   Disposer de tests reproductibles et de mesures objectives.
-   Documenter les choix mathématiques et les limites de chaque méthode.

### Hors périmètre initial

-   Interface graphique ou application mobile.
-   Transmission réseau ou partage intégré.
-   Dissimulation dans la parole en temps réel.
-   Promesse d'invisibilité ou de résistance à toute analyse.
-   Prise en charge immédiate de tous les codecs audio.
-   Cryptographie ou algorithmes DSP propriétaires conçus sans référence
    scientifique.

## 3. Utilisateurs et scénarios

Utilisateur principal : développeur ou curieux en cybersécurité
souhaitant expérimenter localement.

Scénarios principaux :

1.  Cacher un court message dans une musique WAV et le récupérer.
2.  Cacher un document ou une archive dans un fichier audio.
3.  Estimer la quantité de données dissimulable avant de lancer
    l'encodage.
4.  comparer le signal original et le signal modifié.
5.  Vérifier si le message survit à une conversion ou à une compression.
6.  Étudier les compromis entre capacité, qualité audio et robustesse.

## 4. Principes techniques

### 4.1 Pipeline d'encodage

1.  Lire le fichier d'entrée et décoder l'audio vers une représentation
    PCM prise en charge.
2.  Lire le message ou le fichier à embarquer.
3.  Construire un payload versionné contenant les métadonnées
    nécessaires.
4.  Dériver une clé depuis le mot de passe avec Argon2id.
5.  Chiffrer le payload avec AES-256-GCM.
6.  Encoder les bits chiffrés dans les coefficients fréquentiels selon
    l'algorithme choisi.
7.  Reconstruire le signal audio.
8.  Écrire le fichier de sortie et produire un compte rendu.

### 4.2 Pipeline de décodage

1.  Lire et décoder le fichier audio vers PCM.
2.  Détecter la signature et la version du format embarqué.
3.  Extraire les bits et reconstituer le payload.
4.  Valider les longueurs et paramètres avant traitement coûteux.
5.  Dériver la clé avec les paramètres stockés.
6.  Déchiffrer et vérifier l'authenticité AES-GCM.
7.  Restituer le texte ou écrire le fichier extrait.

Un mauvais mot de passe, un payload altéré ou un format non reconnu doit
provoquer une erreur claire, sans produire de sortie partielle présentée
comme valide.

## 5. Cryptographie et format du payload

-   Chiffrement : AES-256-GCM.
-   Dérivation de clé : Argon2id.
-   Sel : aléatoire et propre à chaque encodage.
-   Nonce GCM : aléatoire, unique pour la clé considérée.
-   Tag d'authentification : conservé avec le ciphertext selon le format
    de la bibliothèque.
-   Mot de passe : fourni à l'exécution ; jamais écrit dans le fichier
    ni dans les logs.

Le format embarqué devra être versionné et documenté. Il devra au
minimum permettre d'identifier :

-   une signature (magic bytes) ;
-   la version du format ;
-   l'identifiant de l'algorithme de stéganographie ;
-   les paramètres nécessaires à l'extraction ;
-   les paramètres Argon2id et le sel ;
-   le nonce ;
-   la longueur du payload chiffré ;
-   le ciphertext et son tag d'authentification.

Les tailles de champs, l'ordre des octets, les limites maximales et les
règles de compatibilité seront définis dans `docs/FORMAT.md` avant de
figer la première version stable.

Les métadonnées nécessaires au décodage doivent être protégées contre
les modifications, par exemple via les données associées (AAD)
d'AES-GCM. Les champs nécessaires avant déchiffrement doivent néanmoins
être validés et bornés.

## 6. Audio et algorithmes

### 6.1 Formats

-   **Première cible :** WAV PCM non compressé.
-   Mono et stéréo à prendre en charge progressivement.
-   Profondeurs et fréquences d'échantillonnage supportées à documenter.
-   MP3/AAC : phase ultérieure, après validation du chemin PCM.

Le MP3 est un format avec pertes. Des données insérées dans le signal
peuvent être altérées ou supprimées lors de la compression ou d'un
réencodage. La prise en charge MP3 devra donc être évaluée
expérimentalement, et non supposée robuste.

### 6.2 Algorithmes envisagés

  Algorithme      Rôle dans le projet                                      Priorité
  --------------- -------------------------------------------------------- ----------
  DCT par blocs   Première méthode fréquentielle à implémenter             P0
  FFT / STFT      Méthode de comparaison et analyse spectrale              P1
  QIM             Variante de modulation visant une meilleure robustesse   P2

Ne pas considérer FFT, DCT et STFT comme interchangeables : chaque
méthode a ses conventions, ses contraintes de reconstruction et ses
paramètres.

La première méthode doit définir précisément : taille des blocs,
fenêtre, recouvrement, coefficients utilisés, règle de codage des bits,
synchronisation, normalisation et transformée inverse.

### 6.3 Profils d'utilisation

Trois profils sont prévus à terme :

-   `quality` : privilégier la transparence audio, capacité réduite.
-   `balanced` : compromis entre capacité et qualité.
-   `robust` : privilégier la récupération après perturbations, au prix
    d'une capacité et/ou d'une qualité moindres.

Les profils ne sont pas des garanties. Le comportement réel doit être
mesuré et documenté.

## 7. Fonctionnalités et commandes CLI

La syntaxe ci-dessous est indicative et pourra être ajustée lors de la
conception de la CLI.

### `encode` --- dissimuler des données

``` bash
freqveil encode \
  --input musique.wav \
  --output secret.wav \
  --message "Rendez-vous à 22h" \
  --password-prompt
```

Pour un fichier :

``` bash
freqveil encode \
  --input musique.wav \
  --output secret.wav \
  --file document.pdf \
  --password-prompt
```

Exigences : - accepter soit un texte, soit un fichier, jamais les deux
simultanément ; - demander le mot de passe de manière interactive sans
l'afficher ; - refuser une capacité insuffisante ; - refuser
l'écrasement d'un fichier existant sans `--force` ; - afficher
l'algorithme, le profil, la taille du payload et le résultat.

Éviter de passer le mot de passe directement en argument CLI, car il
peut être visible dans l'historique du shell ou la liste des processus.

### `decode` --- extraire les données

``` bash
freqveil decode \
  --input secret.wav \
  --output-dir extracted \
  --password-prompt
```

Exigences : - détecter si aucun payload n'est présent ; - vérifier
l'intégrité cryptographique ; - éviter les chemins de sortie dangereux
issus de noms de fichiers embarqués ; - ne pas écraser silencieusement
un fichier extrait.

### `analyze` --- analyser la capacité

``` bash
freqveil analyze --input musique.wav
```

Afficher notamment : - format, durée, fréquence d'échantillonnage,
nombre de canaux et profondeur ; - algorithmes disponibles et paramètres
utilisés pour l'estimation ; - capacité théorique, capacité pratique
estimée et surcharge du format ; - capacité nette disponible pour le
payload chiffré ; - capacité exprimée en octets, KiB et éventuellement
en débit ; - hypothèses et limites de l'estimation.

Les estimations doivent être calculées à partir des caractéristiques du
signal et des paramètres réels de l'algorithme. Elles ne doivent pas
être des constantes arbitraires. La capacité effective devra être
vérifiée par un encodage de test ou une simulation fidèle.

La commande doit distinguer : - capacité brute des
emplacements/coefficient sélectionnés ; - surcharge du conteneur et de
la cryptographie ; - redondance ou codes correcteurs éventuels ; -
capacité nette réellement disponible pour les données utilisateur.

### `compare` --- comparer deux fichiers

``` bash
freqveil compare \
  --original musique.wav \
  --modified secret.wav
```

Afficher, selon les métriques pertinentes : - durée et alignement ; -
différence de niveau ; - erreur quadratique moyenne (MSE) ; - rapport
signal/bruit (SNR) ; - éventuellement un indicateur perceptuel adapté,
si son implémentation est fiable.

Ne pas présenter le PSNR comme une mesure universelle de qualité
perceptuelle audio. Toute métrique doit être définie et ses limites
expliquées.

### Commandes ultérieures

-   `capacity` : estimation dédiée, éventuellement avec choix
    d'algorithme et de profil.
-   `benchmark` : essais reproductibles de capacité, qualité et
    robustesse.
-   `inspect` : détails du format embarqué sans révéler le contenu du
    message.

## 8. Capacité, qualité et robustesse : exigences de mesure

L'analyse doit toujours distinguer :

1.  **Capacité théorique** : capacité calculée à partir du nombre
    d'emplacements disponibles selon le modèle.
2.  **Capacité pratique** : capacité réellement utilisable avec les
    paramètres retenus et les contraintes de qualité.
3.  **Capacité nette** : capacité restante après en-tête, chiffrement,
    authentification et redondance.
4.  **Robustesse** : proportion de données récupérées après une
    transformation donnée.

La qualité audio ne doit pas être résumée par un pourcentage arbitraire.
Présenter les métriques mesurées et, lorsque c'est pertinent, une
appréciation qualitative explicitement définie.

Une estimation doit indiquer l'algorithme, le profil, les paramètres,
les hypothèses et la version du moteur de calcul.

## 9. Exigences non fonctionnelles

-   Fonctionnement local, sans réseau obligatoire.
-   Pas de dépendance à un serveur.
-   Rust stable.
-   Gestion propre des fichiers volumineux et des erreurs.
-   Pas de panique sur des entrées utilisateur invalides.
-   Sorties terminal lisibles et scriptables.
-   Codes de sortie cohérents.
-   Possibilité d'un format JSON pour l'analyse à terme.
-   Compatibilité et version du format embarqué documentées.

## 10. Organisation indicative du dépôt

``` text
freqveil/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── README.md
├── AGENTS.md
├── CHANGELOG.md
├── CONTRIBUTING.md
├── docs/
│   ├── ARCHITECTURE.md
│   ├── ALGORITHMS.md
│   ├── FORMAT.md
│   └── SECURITY.md
├── src/
│   ├── main.rs
│   ├── cli.rs
│   ├── error.rs
│   ├── audio/
│   ├── crypto/
│   ├── dsp/
│   ├── steganography/
│   └── analysis/
└── tests/
```

Cette organisation est indicative : ne créer les modules que lorsqu'ils
ont une responsabilité réelle.

## 11. Plan de réalisation par étapes

### Étape 0 --- Initialisation du projet

-   Créer le dépôt Git et le projet Cargo.
-   Définir l'édition Rust et la politique de dépendances.
-   Ajouter `clap`, la gestion d'erreurs et les commandes qualité.
-   Créer `AGENTS.md`, README, changelog et documentation initiale.
-   Mettre en place l'intégration continue si souhaité.

**Critères de validation :** le projet compile ; `--help` et `--version`
fonctionnent ; formatage, Clippy et tests passent.

### Étape 1 --- Lecture et écriture audio WAV

-   Lire un WAV PCM.
-   Extraire les informations audio et les échantillons.
-   Écrire un WAV à partir des mêmes échantillons.
-   Préserver fréquence, canaux et profondeur lorsque le format le
    permet.

**Critères de validation :** test aller-retour sur des fichiers de
référence ; durée et propriétés audio conservées ; erreurs de fichiers
invalides gérées.

### Étape 2 --- Laboratoire DSP

-   Implémenter ou intégrer la DCT retenue.
-   Définir fenêtrage, taille de bloc et reconstruction.
-   Ajouter des tests aller-retour sur signaux synthétiques.
-   Mesurer les erreurs numériques et vérifier la reconstruction.

**Critères de validation :** transformée et inverse validées sur des cas
connus ; conventions documentées ; pas de perte de longueur inattendue.

### Étape 3 --- Première stéganographie sans chiffrement

-   Définir un petit format de payload de test.
-   Implémenter l'insertion d'un message binaire dans les coefficients.
-   Implémenter l'extraction correspondante.
-   Définir la synchronisation et les limites de capacité.
-   Ajouter une détection de payload absent ou invalide.

Cette étape est uniquement un jalon de développement : ne pas considérer
le message en clair comme une fonctionnalité de sécurité.

**Critères de validation :** encoder puis extraire à l'identique sur WAV
PCM ; refus d'un payload trop grand ; tests de limites.

### Étape 4 --- Cryptographie

-   Intégrer Argon2id et AES-256-GCM.
-   Générer sel et nonce sûrs.
-   Définir et versionner l'en-tête cryptographique.
-   Protéger les métadonnées critiques par authentification.
-   Ajouter les tests de vecteurs, mauvais mot de passe et altération.

**Critères de validation :** le payload chiffré est extrait puis
déchiffré correctement ; toute altération ou clé incorrecte échoue sans
livrer de données non authentifiées.

### Étape 5 --- Commandes `encode` et `decode`

-   Finaliser les options CLI.
-   Ajouter la saisie interactive du mot de passe.
-   Gérer texte et fichiers.
-   Gérer les sorties, collisions de noms et erreurs.
-   Documenter les commandes et exemples.

**Critères de validation :** scénarios complets en ligne de commande ;
pas de mot de passe dans les arguments ou logs ; tests d'intégration
passants.

### Étape 6 --- Analyse de capacité

-   Calculer les emplacements disponibles selon l'algorithme.
-   Estimer la capacité théorique et pratique.
-   Soustraire les surcharges du format et de la cryptographie.
-   Afficher la capacité nette en octets et KiB.
-   Vérifier l'estimation par rapport à des essais d'encodage réels.

**Critères de validation :** les valeurs sont traçables, cohérentes et
accompagnées de leurs hypothèses ; la commande n'annonce jamais une
capacité supérieure à ce que l'encodeur peut réellement utiliser.

### Étape 7 --- Analyse de qualité

-   Ajouter MSE et SNR lorsque leur calcul est pertinent.
-   Comparer original et résultat avec alignement correct.
-   Évaluer les limites des métriques.
-   Générer des jeux de test audio reproductibles.

**Critères de validation :** résultats déterministes sur jeux de test ;
unités et définitions affichées ; aucune note de qualité arbitraire.

### Étape 8 --- Robustesse et algorithmes alternatifs

-   Ajouter une suite de transformations audio.
-   Mesurer le taux de récupération et le taux d'erreur binaire.
-   Implémenter FFT/STFT comme méthode expérimentale de comparaison.
-   Étudier QIM comme méthode alternative.
-   Ajouter des profils `quality`, `balanced` et `robust` seulement
    lorsqu'ils ont un comportement mesuré.

**Critères de validation :** résultats documentés par transformation,
algorithme et profil ; limites clairement annoncées.

### Étape 9 --- MP3 et autres formats avec pertes

-   Étudier le chemin de décodage et de réencodage.
-   Tester plusieurs débits et encodeurs.
-   Mesurer la survie du payload après compression.
-   Ne proposer l'encodage MP3 que si la méthode et les limites sont
    clairement définies.

**Critères de validation :** tests reproductibles ; aucune promesse de
robustesse non démontrée ; WAV reste disponible comme format de
référence.

### Étape 10 --- Stabilisation et version 1.0

-   Stabiliser le format embarqué et sa version.
-   Finaliser README, architecture, algorithmes et sécurité.
-   Ajouter des tests de non-régression et benchmarks.
-   Vérifier dépendances et licences.
-   Préparer les binaires et la procédure d'installation.
-   Publier les limites connues et les résultats expérimentaux.

**Critères de validation :** toutes les commandes documentées
fonctionnent ; tests et contrôles qualité passent ; format versionné ;
limites de sécurité et de robustesse explicites.

## 12. Tests d'acceptation globaux

Le projet pourra être considéré comme fonctionnel lorsque les scénarios
suivants seront validés :

-   Un message texte est encodé dans un WAV puis extrait sans
    différence.
-   Un fichier binaire est encodé puis récupéré à l'identique.
-   Un mauvais mot de passe ne permet pas de récupérer le contenu.
-   Une altération du payload est détectée par AES-GCM.
-   Un payload trop volumineux est refusé sans produire un fichier final
    trompeur.
-   `analyze` annonce une capacité nette compatible avec les limites
    réelles de l'encodeur.
-   `compare` fournit des métriques définies et reproductibles.
-   Les transformations testées donnent des résultats de robustesse
    mesurés et documentés.
-   Les tests, Clippy et rustfmt passent.
-   La documentation correspond au comportement réellement livré.

## 13. Risques et points à trancher

-   **Capacité contre qualité :** augmenter la densité d'insertion peut
    rendre les modifications audibles ou détectables.
-   **Robustesse contre capacité :** redondance et modulation robuste
    réduisent souvent la quantité utile.
-   **Compression avec pertes :** MP3/AAC peut supprimer les composantes
    utilisées.
-   **Synchronisation :** le décodeur doit retrouver les blocs et
    paramètres malgré les perturbations supportées.
-   **Détection statistique :** une donnée chiffrée et dissimulée peut
    rester détectable par une analyse stéganographique.
-   **Métadonnées :** l'en-tête doit être récupérable et validé avant
    toute allocation importante.
-   **Format durable :** les évolutions doivent préserver la
    compatibilité ou incrémenter explicitement la version.

## 14. Décisions initiales recommandées

Pour éviter de disperser le développement :

-   Commencer par WAV PCM.
-   Choisir une seule méthode DCT simple, précisément documentée.
-   Valider l'aller-retour DSP avant d'insérer des données.
-   Développer d'abord un payload de test, puis intégrer AES-GCM et
    Argon2id.
-   Construire `encode`, `decode` et `analyze` avant les algorithmes
    alternatifs.
-   Garder FFT/STFT et QIM comme étapes ultérieures.
-   Ne jamais présenter la capacité, la qualité ou la robustesse comme
    des garanties universelles.
