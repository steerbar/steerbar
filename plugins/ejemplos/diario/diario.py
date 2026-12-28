# Escucha lo que hacen los demás agentes y apunta lo que terminan. No sale nada de este ordenador.
from datetime import datetime
from pathlib import Path

from steerbar import Steerbar

NAMES = {'claude': 'Claude', 'chatgpt': 'ChatGPT'}
app = Steerbar()
start = datetime.now().timestamp() * 1000
written = set()


@app.on('change')
def change(session, changed):
    turn = session.get('turn')
    # Un encargo acaba una vez, pero la conversación sigue cambiando después. Y lo que ya estaba
    # acabado al abrir es de otro rato.
    if not turn or not turn['end'] or turn['end'] < start or turn['id'] in written:
        return
    final = session.get('final') or {}
    # La respuesta puede llegar un momento después de acabar
    if turn['reason'] == 'answer' and final.get('at', 0) < turn['at']:
        return
    written.add(turn['id'])
    end = datetime.fromtimestamp(turn['end'] / 1000)
    minutes = round((turn['end'] - turn['at']) / 60000)
    who = NAMES.get(session['app'], session['app'].capitalize())
    title = session.get('title') or session.get('name') or 'Sin título'
    answer = final.get('text', '').strip().split('\n')[0]
    lines = [f"- **{end:%H:%M}** · {who} · {title} · {f'{minutes} min' if minutes else 'menos de 1 min'}"]
    if answer:
        lines.append(f'  {answer[:200]}')
    page = Path(app.data) / f'{end:%Y-%m-%d}.md'
    fresh = not page.exists()
    with page.open('a', encoding='utf-8') as file:
        file.write((f'# {end:%d/%m/%Y}\n\n' if fresh else '') + '\n'.join(lines) + '\n')


app.run()
