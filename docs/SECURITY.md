# Sécurité

## État actuel

Cette version ne chiffre, ne déchiffre et n'insère aucune donnée dans un signal
audio. Elle définit un payload de test non chiffré, avec un CRC-32. Ce CRC
détecte les corruptions accidentelles ; il ne fournit ni confidentialité ni
authentification. Un tiers peut lire les données et recalculer le CRC après
modification. Le payload de test ne doit pas être utilisé pour protéger un
secret.

Aucun mot de passe n'est encore accepté. Aucune clé n'est dérivée ou stockée.

## Objectifs prévus

Le cahier des charges prévoit Argon2id pour la dérivation de clé et
AES-256-GCM pour le chiffrement authentifié, via des bibliothèques
maintenues. Leur intégration devra valider et borner les paramètres avant
consommation de ressources, employer un sel et un nonce générés de façon
sûre, et traiter ensemble les erreurs de mot de passe incorrect et de
ciphertext altéré. Les métadonnées critiques devront être authentifiées comme
données associées.

Le chiffrement ne rend pas la présence des données invisible; la
stéganographie ne garantit pas la résistance à l'analyse ni aux
transformations audio. Ces objectifs ne sont pas encore implémentés ni
évalués.

## Limites du payload de test

- Signature et CRC-32 seulement : pas de confidentialité, pas d'authenticité.
- Le CRC-32 est linéaire et non cryptographique ; il ne résiste pas à une
  modification volontaire.
- Les données sont stockées en clair dans le payload encodé.
- Le format ne doit pas être présenté comme un mécanisme de sécurité.
