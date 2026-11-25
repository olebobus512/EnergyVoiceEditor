"""Простой пресет для Energy Voice Editor: восемь нот гаммы до мажор."""

import json
import sys

# Приложение передаёт информацию о проекте через стандартный ввод.
request = json.load(sys.stdin)
if request.get("apiVersion") != 1:
    raise ValueError("Этот скрипт поддерживает API версии 1")

# Высота нот в формате MIDI: 60 = до первой октавы, 72 = до следующей.
melody = [60, 62, 64, 65, 67, 69, 71, 72]

notes = []
for index, pitch in enumerate(melody):
    notes.append({
        "midi": pitch,       # Высота ноты.
        "start": index,      # Начало: одна доля после предыдущей ноты.
        "duration": 1,       # Длительность в долях.
        "lyric": "la",       # Гласная для пробного голоса.
    })

# В stdout должен быть только JSON: приложение прочитает его как пресет.
json.dump({"name": "My first melody", "notes": notes}, sys.stdout)
