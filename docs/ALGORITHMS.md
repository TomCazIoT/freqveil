# Algorithmes

## État actuel

Le module `freqveil::dsp` fournit une DCT orthonormée, une transformée par
blocs avec fenêtre rectangulaire ou sinus et une transformée de Fourier par
blocs. Le module `freqveil::steganography` définit le payload de test non
chiffré, le modèle de capacité et l'insertion/extraction QIM dans les
coefficients DCT ou FFT. Le module `freqveil::mp3` encode et décode le MP3 via
`rusty_mp3`. Le module `freqveil::robustness` applique des transformations
audio, dont la compression MP3, et mesure le taux d'erreur binaire. Aucune
synchronisation par balayage et aucune mesure de robustesse réelle au-delà
des transformations synthétiques listées ne sont encore disponibles. Le format
de payload et la capacité sont décrits dans `docs/FORMAT.md`.

## DCT-II / DCT-III orthonormée

Pour un bloc de `N` échantillons `x[n]`, avec `n = 0..N-1`, la DCT-II
orthonormée est définie par :

```text
X[0] = sqrt(1/N) * somme_{n=0}^{N-1} x[n]
X[k] = sqrt(2/N) * somme_{n=0}^{N-1} x[n] cos(pi (n + 1/2) k / N),  1 <= k < N
```

La transformée inverse est la DCT-III orthonormée :

```text
x[n] = sqrt(1/N) X[0]
     + sqrt(2/N) * somme_{k=1}^{N-1} X[k] cos(pi (n + 1/2) k / N)
```

Propriétés :

- la paire est orthonormée et conserve l'énergie :
  `somme_n x[n]^2 = somme_k X[k]^2` ;
- la reconstruction est exacte à l'erreur flottante près ;
- aucun facteur d'échelle supplémentaire n'est laissé à l'appelant.

Implémentation : la crate `rustdct` 0.7.1 calcule les DCT-II et DCT-III non
normalisées en `O(N log N)`. Le module applique les facteurs ci-dessus pour
obtenir la forme orthonormée. `rustdct` est distribuée sous licence MIT ou
Apache-2.0.

## Blocs, fenêtres et recouvrement

Deux configurations sont exposées :

- `BlockDctConfig::rectangular(N)` : blocs de `N` échantillons, saut `H = N`,
  fenêtre `w[n] = 1`. Les blocs ne se recouvrent pas.
- `BlockDctConfig::sine_overlap(N)` : `N` pair, saut `H = N/2`, fenêtre
  `w[n] = sin(pi (n + 1/2) / N)`. Les blocs se recouvrent à 50 %.

Analyse du bloc `b` :

1. former `x_b[n] = s[b H + n] * w[n]`, avec des zéros au-delà de la fin du
   signal ;
2. appliquer la DCT-II orthonormée.

Synthèse :

1. appliquer la DCT-III orthonormée au bloc de coefficients ;
2. multiplier par la même fenêtre `w[n]` ;
3. recouvrement-addition dans la sortie ;
4. diviser chaque échantillon par la somme des `w[n]^2` des blocs qui le
   couvrent.

La dernière étape normalise aussi les bords, où un seul bloc contribue. Sans
elle, la fenêtre sinus réduirait l'amplitude au début et à la fin. Les
échantillons de bord ont un poids `w[n]^2` faible ; la division amplifie donc
légèrement l'erreur flottante. La longueur d'origine est conservée dans le
spectre et la synthèse restitue exactement cette longueur, y compris lorsque le
signal n'est pas un multiple de `N`. Le remplissage du dernier bloc n'est jamais
écrit dans la sortie.

Aucune taille de bloc ni aucun profil n'est imposé par défaut : la
configuration est explicite.

## Erreurs numériques mesurées

Mesures obtenues avec `cargo run --release --example dsp_error` sur un signal
synthétique de 10 000 échantillons :

| Transformation | Tailles mesurées | Erreur absolue maximale |
| --- | --- | ---: |
| DCT aller-retour | 2, 3, 4, 5, 8, 16, 32, 64, 128, 256, 1024 | 5.6e-17 à 5.6e-16 |
| Blocs rectangulaires | 16, 64, 256, 1024 | 4.4e-16 à 7.8e-16 |
| Blocs sinus 50 % | 16, 64, 256, 1024 | 5.0e-16 à 5.0e-14 |

Ces valeurs sont des mesures sur un jeu de test, pas une garantie universelle.
Les tests d'intégration imposent des seuils de `1e-10` pour les blocs
rectangulaires et `1e-9` pour les blocs sinus.

## Stéganographie de test : modulation QIM

L'insertion utilise la modulation par index de quantification (QIM) sur les
coefficients DCT. Paramètres du format v2 (`freqveil::pipeline`) :

- canaux traités **séparément** : chaque canal a ses propres blocs. Les bits
  sont répartis bloc par bloc, en alternant les canaux (bloc 0 L, bloc 0 R,
  bloc 1 L...). Le payload est ainsi concentré au début du fichier, dans tous
  les canaux ;
- transformée : DCT par blocs rectangulaires, `N = 64`, saut `H = 64` ;
- coefficients utilisés : tous les coefficients AC (`1..64`) de chaque bloc ;
  le coefficient DC (`0`) est exclu pour éviter une dérive de la moyenne ;
- pas de quantification **relatif à la pleine échelle** :
  `Q = max(16, 2^(bits-1-11))`, soit `Q = 16` en 8 et 16 bits, `4096` en 24 bits
  et `2^20` en 32 bits. La distorsion relative est donc la même qu'en 16 bits
  quelle que soit la profondeur. Le plancher de 16 est le plus petit pas qui
  résiste à l'arrondi entier, ce qui rend l'insertion très audible en 8 bits ;
- un bit par coefficient AC, soit 63 bits par bloc **complet**. Un dernier bloc
  partiel n'est jamais utilisé : la synthèse ne réécrit que ses premiers
  échantillons, et à la ré-analyse il est complété par des zéros, ce qui donne
  d'autres coefficients. Il ne peut donc pas transporter de bits.

Encodage d'un bit `b` dans un coefficient `c` :

```text
q = round(c / Q)
si (q mod 2) != b :
    si c / Q >= q : q = q + 1   (voisin du côté du résidu)
    sinon         : q = q - 1
c' = q * Q
```

Le voisin choisi est celui du côté du résidu : la modification est bornée par
`Q`, contre `1,5 Q` avec un décalage systématique `q + 1`, et le biais vers le
haut disparaît. L'extraction ne lit que la parité, donc les deux voisins se
décodent de la même façon. Ce choix est compatible avec les fichiers produits
par les versions précédentes.

Extraction :

```text
q = round(c' / Q)
b = q mod 2
```

La quantification est suffisamment grossière pour survivre à la conversion des
échantillons reconstruits en PCM entier : pour `N = 64`, une erreur
d'arrondi d'un demi-échantillon produit une erreur de coefficient d'environ
`sqrt(64) / 2 = 4`, inférieure à `Q / 2 = 8`. Le bit est donc récupéré après
lecture/écriture WAV PCM **tant qu'aucun échantillon n'est écrêté**. Un signal
proche de la pleine échelle peut être écrêté après insertion. Pour ne pas
dépendre de cette hypothèse, la commande `encode` ré-extrait le payload depuis
les échantillons entiers avant d'écrire le fichier. En cas d'échec, elle refuse
d'écrire et indique la réduction de niveau à appliquer.

L'extraction suppose que l'insertion commence au premier échantillon et que la
même configuration de blocs est utilisée. Aucun balayage de synchronisation
n'est implémenté : un signal sans payload produit une erreur de format ou de
CRC. Les données sont lues dans l'ordre des blocs et des coefficients AC.

Le format v1, encore lu par `decode`, opérait sur le flux **entrelacé** L/R
avec `Q = 16` fixe. Un bloc stéréo y mélangeait 32 trames des deux canaux, ce
qui n'a pas de sens pour une transformée fréquentielle. Le format v2 corrige ce
point.

Conséquence mesurée (test `version_2_survives_24_to_16_bit_conversion`) :
avec un pas relatif, la conversion d'un fichier v2 de 24 à 16 bits par
division par 256 et arrondi divise les coefficients par 256. Le pas devient
alors exactement `Q = 16`, celui qu'attend le décodeur en 16 bits, et l'erreur
d'arrondi (environ 4) reste sous `Q/2`. Le payload est récupéré. Avec le
format v1 (`Q = 16` en 24 bits), cette conversion détruisait le payload. La
conversion stéréo vers mono (moyenne L/R) détruit toujours le payload, car les
deux canaux portent des bits différents.

## Métriques de qualité

La commande `compare` calcule sur le préfixe commun de deux signaux PCM de même
format :

- `MSE = (1/N) * somme_{i=0}^{N-1} (y[i] - x[i])^2` ;
- `SNR = 10 * log10(somme x[i]^2 / somme (y[i] - x[i])^2)` en dB ;
- différence de niveau = `20 * log10(RMS(y) / RMS(x))` en dB ;
- erreur absolue maximale.

Ces métriques mesurent l'erreur d'échantillon. Elles ne représentent pas la
qualité perçue et ne tiennent pas compte de l'alignement temporel au-delà du
préfixe commun. Un SNR infini est affiché lorsque l'erreur est nulle.

## Transformée de Fourier par blocs

Une méthode expérimentale utilise une FFT complexe par blocs rectangulaires non
recouvrants. Les coefficients indépendants d'un signal réel sont les bins
`1..=N/2`. L'insertion modifie la partie réelle de chaque bin sélectionné et
de son conjugué, avec le même pas `Q = 16` et la même règle QIM. Seuls les
blocs complets sont utilisés. Le payload de test utilise l'identifiant
d'algorithme `1` (`BlockFft`). Cette méthode n'est accessible que par l'API ;
elle n'est pas utilisée par la CLI. La partie imaginaire est conservée
pour préserver la symétrie conjuguée. La capacité est de `N/2` bits par bloc,
soit 32 bits pour `N = 64`, contre 63 bits pour la DCT.

La reconstruction prend la partie réelle de la FFT inverse et divise par `N`.
La méthode est moins dense et n'a pas été évaluée pour la robustesse ou la
qualité perçue.

## MP3

Le module `freqveil::mp3` (feature Cargo `mp3`, désactivée par défaut) utilise
`rusty_mp3` 1.2.2 pour encoder et décoder le MP3 (MPEG-1/2/2.5 Layer III).
L'encodage convertit les échantillons PCM entiers en `f32` dans `[-1, 1]`,
encode en CBR, puis le décodage restitue des échantillons `f32`. La conversion
retourne du PCM entier.

La compression MP3 modifie le signal et la longueur : le décodeur restitue
d'abord le délai de l'encodeur, puis le signal, complété jusqu'à un nombre
entier de trames MP3. Le décodage peut dépasser la pleine échelle : les
échantillons sont saturés et comptés. Le laboratoire compense le délai par
intercorrélation (voir ci-dessous). Avec `rusty_mp3` 1.2.2, le délai mesuré est
de **2209 trames** à 128 et 64 kbps, stable d'un essai à l'autre.

## Robustesse mesurée

Le module `freqveil::robustness` mesure la vraie chaîne v2
(`pipeline::encode`) : conteneur chiffré, cadre v2, QIM par canal. Pour chaque
transformation, il donne :

- le BER sur les bits du cadre (en-tête compris), relus par
  `pipeline::extract_v2_bits` ;
- la récupération des données, c'est-à-dire `pipeline::decode` renvoie
  exactement les données d'origine ;
- le nombre d'échantillons saturés et, pour le MP3, le délai compensé.

Une transformation qui échoue est signalée comme erreur, avec un BER
« n/a » : aucune valeur par défaut n'est inventée.

**Compensation du délai.** Le délai est le décalage `0..=4096` trames qui
maximise l'intercorrélation du premier canal sur 16 384 trames au plus. La
sortie est ensuite coupée à la longueur d'origine. Ce calcul utilise le signal
de référence, qu'un vrai destinataire n'a pas : les résultats MP3 sont donc un
**cas favorable**. Le décodeur `freqveil decode` ne compense aucun délai.

Mesures obtenues avec `cargo run --release --example robustness --features mp3`
sur deux signaux synthétiques de 8192 trames, 16 bits, 48 kHz (`Q = 16`) :
un mono, et un stéréo dont les canaux diffèrent (fréquences, phases et niveaux
distincts). Payload : 15 octets, soit 856 bits de cadre. Le sel et le nonce
sont aléatoires, donc les bits du cadre changent à chaque essai : le tableau
donne l'intervalle observé sur 5 essais. Aucun échantillon n'a été saturé.

| Transformation | BER mono | Récupéré (mono) | BER stéréo | Récupéré (stéréo) |
| --- | ---: | --- | ---: | --- |
| Volume ×0,5 | 0,27 à 0,30 | non | 0,27 à 0,29 | non |
| Volume ×2,0 | 0,33 à 0,35 | non | 0,34 à 0,36 | non |
| Bruit additif, amplitude 1 | 0 | oui (5/5) | 0 | oui (5/5) |
| Bruit additif, amplitude 5 | 0,005 à 0,008 | non | 0,005 à 0,006 | non |
| Quantification 12 bits | 0,067 à 0,079 | non | 0,074 à 0,095 | non |
| Quantification 8 bits | 0,48 à 0,51 | non | 0,47 à 0,52 | non |
| Troncature à 4096 échantillons | 0 | oui (5/5) | 0 | oui (5/5) |
| Recadrage 1024..5120 | 0,41 à 0,43 | non | 0,38 à 0,41 | non |
| Rééchantillonnage ×0,5 | 0,45 à 0,50 | non | 0,43 à 0,49 | non |
| Rééchantillonnage ×2,0 | 0,44 à 0,46 | non | 0,43 à 0,48 | non |
| Conversion mono | 0 (sans effet) | oui (5/5) | 0,42 à 0,44 | non |
| Conversion stéréo | 0,35 à 0,39 | non | 0 (sans effet) | oui (5/5) |
| MP3 128 kbps, délai compensé | 0,030 à 0,054 | non | 0,35 à 0,39 | non |
| MP3 64 kbps, délai compensé | 0,23 à 0,30 | non | 0,41 à 0,44 | non |

Précautions de lecture :

- Le cadre transporte un texte chiffré, donc des bits quasi aléatoires : un BER
  proche de 0,5 correspond au hasard, pas à une récupération partielle.
- Sans code correcteur, une seule erreur de bit suffit à faire échouer le
  CRC-32 ou le tag GCM. Un BER faible mais non nul (bruit d'amplitude 5,
  MP3 128 kbps en mono) donne donc « non récupéré ».
- L'ancienne valeur MP3 de 0,3992 venait d'un délai non compensé : le décodeur
  lisait le délai de l'encodeur et rendait des bits tous nuls. Elle ne mesurait
  pas le codec.
- La conversion stéréo vers mono est maintenant mesurée sur un vrai signal
  stéréo : le mélange des deux canaux détruit la parité QIM (BER proche du
  hasard). Le format v2 traite les canaux séparément et ne survit pas à un
  mélange.
- Le MP3 stéréo est bien plus destructeur que le MP3 mono au même débit ; la
  cause (stéréo jointe, répartition du débit) n'a pas été analysée.
- `ResampleNearest` est un rééchantillonnage par plus proche voisin, sans
  filtrage. Ce n'est pas un rééchantillonneur réaliste.

Ces résultats montrent que la QIM à pas fixe n'est pas invariante à
l'échelle, n'est pas robuste au rééchantillonnage, au recadrage, au mélange
des canaux ni au MP3, et survit à un bruit faible et à la troncature lorsque le
payload tient dans le préfixe conservé. Ce sont des mesures sur un jeu de test,
pas une promesse.

## Performances mesurées

Le pipeline ne transforme que les blocs utiles. `encode` analyse et resynthétise
les `ceil(bits / 63)` premiers blocs, répartis entre les canaux, et copie les
autres échantillons tels quels. Les tests garantissent que ces échantillons
sont identiques au bit près. `decode` lit d'abord les blocs de l'en-tête
(16 octets, soit 3 blocs), puis seulement ceux du cadre annoncé. Le coût dépend
donc de la taille du payload, et non de la durée du fichier.

Mesures de bout en bout de la CLI sur un WAV stéréo 16 bits de 5 minutes à
44,1 kHz (50 Mio, 26,5 M échantillons), avec un message de 15 octets, en build
release. Le pic RSS est mesuré par `wait4`, sur 3 essais :

| Commande | Avant (commit du lot B) | Après | Pic RSS avant | Pic RSS après |
| --- | ---: | ---: | ---: | ---: |
| `encode` | 3,0 à 3,3 s | 0,77 à 0,89 s | 1 140 Mio | 206 Mio |
| `decode` | 1,0 à 1,3 s | 0,50 à 0,58 s | 432 Mio | 124 Mio |
| `analyze` | 0,48 s | 0,49 s | 104 Mio | 104 Mio |

`cargo run --release --example pipeline_bench` mesure le pipeline seul, sur le
même signal en mémoire : `encode` environ 93 ms, dont environ 36 ms pour
Argon2id ; extraction sans mot de passe environ 24 µs ; déchiffrement environ
36 ms. Le temps restant de la CLI vient de la lecture et de l'écriture WAV
(`hound`, environ 0,5 s pour 50 Mio). C'est désormais le poste dominant. Ces
valeurs dépendent de la machine : ce sont des mesures, pas des garanties.

## Limites

- La DCT est appliquée indépendamment à chaque bloc ; ce n'est pas une MDCT.
- La sélection des coefficients est fixe (tous les AC) et n'est pas optimisée
  pour la qualité perçue.
- La QIM à pas fixe n'est pas invariante à l'échelle, ni robuste au
  rééchantillonnage ou au recadrage.
- La FFT expérimentale a une capacité plus faible et n'a pas été évaluée pour
  la robustesse.
- La compression MP3 a été testée avec `rusty_mp3`, délai compensé : le
  payload n'est pas récupéré avec la QIM à pas fixe actuelle, même à 128 kbps
  en mono où le BER descend à environ 4 %.
- La conversion stéréo vers mono détruit le payload v2.
- Aucun profil `quality`, `balanced` ou `robust` n'est encore défini avec un
  comportement mesuré.
