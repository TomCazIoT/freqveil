# Format embarqué

## État actuel

Aucun format de payload stéganographique n'est défini ou pris en charge.
L'application lit et écrit actuellement des conteneurs WAV PCM entier
mono/stéréo de 8, 16, 24 ou 32 bits par échantillon. Les données IEEE float
et les autres nombres de canaux sont refusés. La lecture/écriture WAV est
assurée par Hound 3.5.1; les métadonnées WAV hors du `WavSpec` pris en charge
ne sont pas préservées.

## Exigences avant stabilisation

La première version devra documenter la signature, la version, les champs,
l'ordre des octets, les limites de longueur, les paramètres d'extraction et
les règles de compatibilité. Les longueurs et paramètres devront être
validés avant toute allocation coûteuse. Les métadonnées critiques devront
être authentifiées lorsque le format cryptographique sera intégré.