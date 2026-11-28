# Test audio samples

Real recordings under Creative Commons licences, to try `freqveil` on
something other than synthetic sine waves. All files were downloaded from
Wikimedia Commons on 2026-11-28, unchanged (only renamed); the SHA-1 below
matches the checksum published by Commons.

| File | Content | Format | Duration | Net capacity |
| --- | --- | --- | ---: | ---: |
| `speech_fr_penser.wav` | French word "penser", spoken | mono, 16 bits, 48 kHz | 1.14 s | 6,633 bytes |
| `speech_id_phrase.wav` | Short spoken phrase (Commons description: "Indonesian Phrases") | mono, 16 bits, 24 kHz | 4.25 s | 12,452 bytes |
| `bird_antefasy.wav` | Bird song | stereo, 16 bits, 44.1 kHz | 1.24 s | 13,342 bytes |
| `drum_roll.wav` | Rimshot drum roll | stereo, 16 bits, 44.1 kHz | 7.24 s | 78,421 bytes |
| `guitar_chords.wav` | Spanish guitar chords | stereo, 16 bits, 44.1 kHz | 12.04 s | 130,601 bytes |

The capacities are those printed by `freqveil analyze`. Every file was
encoded at its full capacity with random data, decoded, and compared byte for
byte: all five round trips succeeded, without clipping. The SNR measured by
`freqveil compare` at full capacity was between 40 and 49 dB (it is higher for
smaller payloads). No 24- or 32-bit file is included.

## Try it

```sh
freqveil analyze -i samples/guitar_chords.wav
printf 'Meet at 10pm' | freqveil encode -i samples/guitar_chords.wav \
  -o /tmp/stego.wav --message-stdin --password-prompt
freqveil compare --original samples/guitar_chords.wav --modified /tmp/stego.wav
freqveil decode -i /tmp/stego.wav -o /tmp/message.txt --password-prompt
```

## Licences and attribution

The licence of each file applies to that file only; it is independent of the
MIT licence of the code.

| File | Original | Author | Licence | SHA-1 |
| --- | --- | --- | --- | --- |
| `speech_fr_penser.wav` | [LL-Q150 (fra)-Eihel-penser.wav](https://commons.wikimedia.org/wiki/File:LL-Q150_(fra)-Eihel-penser.wav) | Eihel (Lingua Libre) | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | `252177153dc8c505086e155d4384a21ba7eff388` |
| `speech_id_phrase.wav` | [The forecast says it will rain tomorrow.wav](https://commons.wikimedia.org/wiki/File:The_forecast_says_it_will_rain_tomorrow.wav) | Czechcamp | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | `0fccc0a9cbe1bf3148977763c63aacddacc5be63` |
| `bird_antefasy.wav` | [Bird in Antefasy.wav](https://commons.wikimedia.org/wiki/File:Bird_in_Antefasy.wav) | Gasybeaugosse2020 | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | `4a624d6947288a75d3f1e2961425c11b411f8fb1` |
| `drum_roll.wav` | [Kevin MacLeod assorted rimshots - 4-second roll.wav](https://commons.wikimedia.org/wiki/File:Kevin_MacLeod_assorted_rimshots_-_4-second_roll.wav) | Kevin MacLeod | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) | `1ba0b0eb2e8ba3e6797701a3a55b278551260e3d` |
| `guitar_chords.wav` | [Audio files of spanish guitar chords 03.wav](https://commons.wikimedia.org/wiki/File:Audio_files_of_spanish_guitar_chords_03.wav) | Wilfredor | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | `f6c9e12a613126ebcb60f79afec9fa7429f3794e` |

Required attribution for `drum_roll.wav` (CC BY 3.0):

> "Assorted Rimshots - 4-second roll" by Kevin MacLeod (incompetech.com),
> licensed under Creative Commons: By Attribution 3.0,
> https://creativecommons.org/licenses/by/3.0/. File renamed, content
> unchanged.

CC0 files need no attribution; the authors are credited anyway. A stego file
made from `drum_roll.wav` is a modified version of it: if you share it, keep
the attribution above and say that it was modified.
