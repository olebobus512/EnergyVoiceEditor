"""Neon Night — 16 тактов электронной миниатюры для Energy Voice Editor.

Выберите тембр Synthesizer или Soft Bell на дорожке перед воспроизведением.
Все партии собраны в одном клипе: формат Python-пресета пока создаёт один клип.
"""

import json
import sys

request = json.load(sys.stdin)
if request.get("apiVersion") != 1:
    raise ValueError("Требуется API пресетов версии 1")

TEMPO = 128
notes = []


def note(pitch, start, duration, lyric="la"):
    notes.append({"midi": pitch, "start": start, "duration": duration, "lyric": lyric})


# Am–F–C–G: бас, трезвучие для арпеджио и верхние ноты аккорда.
chords = [
    (45, [57, 60, 64], [69, 72]),
    (41, [53, 57, 60], [69, 72]),
    (48, [55, 60, 64], [67, 72]),
    (43, [55, 59, 62], [67, 71]),
]

# Четыре варианта мелодии: высота, позиция внутри такта, длительность.
phrases = [
    [(76, 0, .75), (79, 1, .5), (81, 1.75, .75), (79, 2.75, .5), (76, 3.5, .5)],
    [(72, 0, .5), (76, .75, .5), (77, 1.5, 1), (76, 2.75, .5), (72, 3.5, .5)],
    [(76, 0, .5), (79, .75, .5), (84, 1.5, 1), (79, 2.75, .5), (76, 3.5, .5)],
    [(74, 0, .75), (79, 1, .5), (83, 1.75, .75), (81, 2.75, .5), (79, 3.5, .5)],
]

for bar in range(16):
    start = bar * 4
    bass, chord, upper = chords[bar % 4]

    # Вступление постепенно набирает плотность, финал разрешается в ля.
    if bar >= 2 and bar < 15:
        for offset in (0, 1.5, 2.5, 3.25):
            note(bass if offset != 2.5 else bass + 12, start + offset, .34, "u")
    elif bar == 15:
        note(45, start, 3.8, "u")

    pattern = [0, 1, 2, 1, 0, 1, 2, 1]
    for step, degree in enumerate(pattern):
        if bar < 2 and step % 2:
            continue
        if bar == 15 and step >= 4:
            break
        note(chord[degree], start + step * .5, .32, "o")

    if 4 <= bar < 15:
        for pitch, offset, duration in phrases[bar % 4]:
            # Второе проведение мелодии поднимается на октаву на отдельных нотах.
            if 12 <= bar < 15 and offset == 1.5 and pitch <= 72:
                pitch += 12
            note(pitch, start + offset, duration, "a")

    if bar in (7, 11):
        for i, pitch in enumerate(upper):
            note(pitch + 12, start + 3 + i * .5, .4, "i")
    if bar == 15:
        for pitch in (57, 60, 64, 69, 72, 76):
            note(pitch, start + 2, 1.9, "a")

notes.sort(key=lambda item: (item["start"], item["midi"]))
json.dump({"name": "Neon Night", "tempo": TEMPO, "notes": notes}, sys.stdout)
