# En la ficha: "run": ["py", "-3", "loro.py"]
from steerbar import Steerbar

app = Steerbar()
app.session('1', {'name': 'Escríbeme algo', 'status': 'idle'})

@app.on('message')
def message(session, text):
    app.session(session, {'status': 'busy'})
    answer = 'Has dicho: ' + text      # Aquí va tu agente
    app.session(session, {'status': 'idle'}, answer)

app.run()
