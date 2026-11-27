# Algorithmes

## État actuel

Aucun algorithme DSP ou stéganographique n'est implémenté. La bibliothèque
peut lire et réécrire des échantillons WAV PCM entiers sans transformation;
le binaire CLI fournit toujours uniquement `--help` et `--version`.

## Direction prévue

Le cahier des charges donne la priorité à une DCT par blocs, après le
jalon de lecture/écriture WAV PCM. Avant toute insertion de données, la
convention de transformée, les fenêtres, le recouvrement, la normalisation,
les coefficients, le codage des bits, la synchronisation et la reconstruction
devront être définis et testés. Cette direction n'est pas une fonctionnalité
disponible.