# Sécurité

## État actuel

Cette version ne dissimule, ne chiffre et ne déchiffre aucune donnée. Elle
n'accepte aucun mot de passe et ne doit pas être considérée comme un outil de
protection de contenu.

## Objectifs prévus

Le cahier des charges prévoit Argon2id pour la dérivation de clé et
AES-256-GCM pour le chiffrement authentifié, via des bibliothèques
maintenues. Leur intégration devra valider et borner les paramètres avant
consommation de ressources, employer un sel et un nonce générés de façon
sûre, et traiter ensemble les erreurs de mot de passe incorrect et de
ciphertext altéré.

Le chiffrement ne rend pas la présence des données invisible; la
stéganographie ne garantit pas la résistance à l'analyse ni aux
transformations audio. Ces objectifs ne sont pas encore implémentés ni
évalués.