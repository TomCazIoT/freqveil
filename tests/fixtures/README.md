# Fichiers de référence du format embarqué

Fichiers WAV synthétiques (sinusoïdes générées, aucun contenu privé) utilisés
par `tests/format_compat.rs` pour vérifier que chaque version du format reste
décodable.

| Fichier | Version | Format audio | Message |
| --- | --- | --- | --- |
| `v1_mono16.wav` | 1 | mono, 16 bits, 4096 échantillons | `freqveil v1 fixture mono16` |
| `v1_stereo24.wav` | 1 | stéréo, 24 bits, 4096 trames | `freqveil v1 fixture stereo24` |
| `v2_mono16.wav` | 2 | mono, 16 bits, 4096 échantillons | `freqveil v2 fixture mono16` |
| `v2_stereo24.wav` | 2 | stéréo, 24 bits, 4096 trames | `freqveil v2 fixture stereo24` |

Mot de passe de test : `fixture-password`.

Sources : `sin(0,1 n) × 1000` (mono 16 bits) et `sin(0,1 n) × 400000` sur
les échantillons entrelacés (stéréo 24 bits), à 44,1 kHz. Les fichiers v1 ont
été produits par le commit `993944c`, les fichiers v2 par le commit qui
introduit le format v2. Ne pas les régénérer : ils doivent rester figés.
