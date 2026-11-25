"""After the Rain — оригинальная фортепианная миниатюра для Energy Voice Editor.

32 такта, 96 BPM, около 80 секунд. Выберите инструмент Piano.
Настройки → Расширения → выбрать этот .py → разрешить запуск → применить.
API v1 собирает бас, аккомпанемент и мелодию в один инструментальный клип.
Вокальный синтез этот пресет не запускает. Внешние библиотеки не нужны.
"""
import json
import sys


def compose():
    notes = []

    def add(midi, beat, length):
        notes.append({"midi": midi, "start": round(beat, 4),
                      "duration": round(length, 4), "lyric": "la"})

    # Dm9 → Bbmaj7 → Fmaj7 → Cadd9; затем контрастная середина.
    harmony = [
        (38, [53, 57, 60, 64]), (34, [53, 57, 58, 62]),
        (41, [53, 57, 60, 64]), (36, [52, 55, 60, 62]),
    ]
    bridge = [
        (43, [53, 57, 58, 62]), (38, [53, 57, 60, 65]),
        (34, [53, 57, 58, 62]), (33, [52, 55, 57, 61]),
    ]
    # Мелодия с паузами, затактами и длинными окончаниями.
    melody = [
        [(69, 0, .75), (72, 1, .5), (76, 1.75, .75), (74, 3, .9)],
        [(72, .25, .5), (69, 1, .75), (70, 2, .5), (69, 3, .8)],
        [(67, 0, .75), (69, 1, .5), (72, 2, 1.4), (76, 3.5, .4)],
        [(74, 0, .9), (72, 1.5, .5), (67, 2.5, 1.2)],
    ]
    middle = [
        [(70, .5, .75), (74, 1.5, .75), (77, 2.5, 1.2)],
        [(76, 0, .5), (74, .75, .5), (72, 1.5, .5), (69, 2.5, 1.2)],
        [(70, 0, 1.4), (69, 1.75, .5), (65, 2.5, 1.2)],
        [(67, .5, .5), (69, 1.25, .5), (73, 2, 1.7)],
    ]
    pattern = [0, 2, 1, 3, 2, 1, 3, 2]
    for bar in range(31):
        beat = bar * 4
        contrasting = 16 <= bar < 24
        bass, chord = (bridge if contrasting else harmony)[bar % 4]
        sparse = bar < 4 or bar >= 28
        add(bass, beat, 1.8 if sparse else 1.25)
        if not sparse:
            add(bass + 12, beat + 2, 1.4)
        for step, index in enumerate(pattern):
            if sparse and step % 2:
                continue
            # Небольшой сдвиг правой руки относительно баса.
            add(chord[index], beat + step * .5 + .025, .43 if not sparse else .8)
        if bar >= 4:
            phrase = (middle if contrasting else melody)[bar % 4]
            for midi, offset, duration in phrase:
                add(midi, beat + offset, duration)
                # Реприза становится шире, но сохраняет узнаваемый мотив.
                if 24 <= bar < 28 and offset == 0:
                    add(midi + 12, beat + offset + .015, duration * .85)
        elif bar == 3:
            add(67, beat + 3, .4)
            add(69, beat + 3.5, .4)

    # Финальное разрешение вместо внезапного обрыва цикла.
    for i, midi in enumerate([38, 50, 57, 62, 65, 69, 74]):
        add(midi, 124 + i * .045, 3.65 - i * .045)
    notes.sort(key=lambda note: (note["start"], note["midi"]))
    return {"name": "After the Rain — piano", "tempo": 96, "notes": notes}


if __name__ == "__main__":
    request = json.load(sys.stdin)
    if request.get("apiVersion") != 1:
        raise ValueError("This preset requires Energy preset API v1")
    json.dump(compose(), sys.stdout, ensure_ascii=True)
