# Algorithmes

## État actuel

## État actuel

Le module `freqveil::dsp` fournit une DCT orthonormée et une transformée par
blocs avec fenêtre rectangulaire ou sinus. Le module
`freqveil::steganography` définit le payload de test non chiffré, le modèle
de capacité et l'insertion/extraction QIM dans les coefficients DCT. Aucune
synchronisation par balayage, aucun chiffrement et aucune mesure de qualité
ou de robustesse ne sont encore implémentés. Le format de payload et la
capacité sont décrits dans `docs/FORMAT.md`.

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
coefficients DCT. Paramètres actuels :

- transformée : DCT par blocs rectangulaires, `N = 64`, saut `H = 64` ;
- coefficients utilisés : tous les coefficients AC (`1..64`) de chaque bloc ;
  le coefficient DC (`0`) est exclu pour éviter une dérive de la moyenne ;
- pas de quantification : `Q = 16` ;
- un bit par coefficient AC, soit 63 bits par bloc.

Encodage d'un bit `b` dans un coefficient `c` :

```text
q = round(c / Q)
si (q mod 2) != b : q = q + 1
c' = q * Q
```

Extraction :

```text
q = round(c' / Q)
b = q mod 2
```

La quantification est suffisamment grossière pour survivre à la conversion des
échantillons reconstruits en PCM entier : pour `N = 64`, une erreur
d'arrondi d'un demi-échantillon produit une erreur de coefficient d'environ
`sqrt(64) / 2 = 4`, inférieure à `Q / 2 = 8`. Le bit est donc récupéré même
après lecture/écriture WAV PCM.

L'extraction suppose que l'insertion commence au premier échantillon et que la
même configuration de blocs est utilisée. Aucun balayage de synchronisation
n'est implémenté : un signal sans payload produit une erreur de format ou de
CRC. Les données sont lues dans l'ordre des blocs et des coefficients AC.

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

## Limites

- La DCT est appliquée indépendamment à chaque bloc ; ce n'est pas une MDCT.
- Aucun coefficient n'est encore sélectionné, quantifié ou modifié.
- La capacité, la qualité audio et la robustesse ne sont pas mesurées.
- La fenêtre sinus et le recouvrement ne constituent pas une promesse de
  robustesse face à une compression avec pertes.
