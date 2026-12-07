#!/usr/bin/env python3
"""Prueba de humo del navegador de la clase en Linux (ver LEEME.md).

Arranca Xvfb + openbox, un sitio «externo» local y la aplicación de ./src/main.rs, cuyo navegador
es el anfitrión REAL de Aula Digital (src-tauri/src/navegador.rs + src-tauri/js/aula-nav.js).
Le pide lo mismo que le pediría el núcleo y comprueba, con ratón y teclado de verdad (xdotool),
lo que pasa en las ventanas y en la página.

Uso:  python3 tools/humo-navegador/humo.py [--sin-compilar] [--salida CARPETA] [-- argumentos de cargo]
Sale con 0 si todo pasa. Deja informe.txt, app.log y fotos en la carpeta de salida.

Límites: UN solo monitor (Xvfb no simula dos) y WebKitGTK, no WebView2.
"""
import json, os, re, shutil, socket, struct, subprocess, sys, time, zlib

AQUI = os.path.dirname(os.path.abspath(__file__))
RAIZ = os.path.dirname(os.path.dirname(AQUI))
args = sys.argv[1:]
cargo_extra = []
if "--" in args:
    cargo_extra = args[args.index("--") + 1:]
    args = args[:args.index("--")]
OUT = os.path.abspath(args[args.index("--salida") + 1]) if "--salida" in args else os.path.join(AQUI, "salida")
OBJ = os.environ.get("CARGO_TARGET_DIR") or os.path.join(AQUI, "target")
BIN = os.path.join(OBJ, "debug", "humo-navegador")
PUERTO, PUERTO_MARCO, CTRL = 18531, 18533, 18532
SITE = f"http://127.0.0.1:{PUERTO}"
W, H = 1600, 900
NAV = "Aula Digital · Página web"
MI = "Mi pantalla (humo)"
ALUMNOS = "Aula Digital · Pantalla de alumnos"

if "--sin-compilar" not in args:
    r = subprocess.run(["cargo", "build"] + cargo_extra, cwd=AQUI)
    if r.returncode != 0:
        sys.exit("no se pudo compilar la prueba de humo")

shutil.rmtree(OUT, ignore_errors=True)
os.makedirs(OUT)
rep = open(os.path.join(OUT, "informe.txt"), "w")
fallas, total = [], 0


def say(*a):
    line = " ".join(str(x) for x in a)
    print(line, flush=True)
    rep.write(line + "\n")
    rep.flush()


def check(name, cond, detail=""):
    global total
    total += 1
    say(("  PASA  " if cond else "  FALLA ") + name + (" · " + str(detail) if detail != "" else ""))
    if not cond:
        fallas.append(name)
    return bool(cond)


DISPLAY = next(f":{n}" for n in range(78, 99) if not os.path.exists(f"/tmp/.X11-unix/X{n}"))
home = os.path.join(OUT, "home")
materiales = os.path.join(OUT, "materiales")
os.makedirs(materiales)
shutil.copy(os.path.join(RAIZ, "crates", "aula-core", "demo", "lectura.pdf"), os.path.join(materiales, "lectura.pdf"))
shutil.copy(os.path.join(RAIZ, "crates", "aula-core", "demo", "video-pare.webm"), os.path.join(materiales, "video.webm"))
open(os.path.join(materiales, "secreto.txt"), "w").write("MATERIAL-PRIVADO del profesor")
PDF_BYTES = os.path.getsize(os.path.join(materiales, "lectura.pdf"))

env = dict(os.environ)
env.update(DISPLAY=DISPLAY, HOME=home, HUMO_CTRL=str(CTRL), HUMO_MATERIALES=materiales, WEBKIT_DISABLE_DMABUF_RENDERER="1",
           WEBKIT_DISABLE_COMPOSITING_MODE="1", GDK_BACKEND="x11", NO_AT_BRIDGE="1", no_proxy="127.0.0.1,localhost",
           # Una configuración regional que existe en cualquier máquina: con una que no está instalada
           # todo queda en «C» y las herramientas de X escriben los títulos con tildes como «\\302\\267».
           LANG="C.UTF-8", LC_ALL="C.UTF-8")
for k, d in (("XDG_DATA_HOME", "data"), ("XDG_CACHE_HOME", "cache"), ("XDG_CONFIG_HOME", "config")):
    env[k] = os.path.join(home, d)
    os.makedirs(env[k], exist_ok=True)
for k in ("http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY", "all_proxy", "ALL_PROXY", "WAYLAND_DISPLAY"):
    env.pop(k, None)
# Sin servicios del escritorio: en una máquina con sesión de D-Bus (la de GitHub), GTK y WebKit
# les preguntan cosas al portal, a dconf o a gvfs, que ahí no contestan y frenan el arranque.
env["XDG_RUNTIME_DIR"] = os.path.join(home, "run")
os.makedirs(env["XDG_RUNTIME_DIR"], mode=0o700, exist_ok=True)
env.update(DBUS_SESSION_BUS_ADDRESS="disabled:", GTK_USE_PORTAL="0", GIO_USE_VFS="local", GSETTINGS_BACKEND="memory")

procs = []


def sh(cmd, **kw):
    return subprocess.run(cmd, shell=True, env=env, capture_output=True, text=True, **kw)


# UN solo monitor: Xvfb acepta `xrandr --setmonitor` y no cambia nada, y con +xinerama las dos
# pantallas quedan superpuestas. La geometría de DOS monitores no se puede comprobar aquí.
procs.append(subprocess.Popen(["Xvfb", DISPLAY, "-screen", "0", f"{W}x{H}x24", "-nolisten", "tcp"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
time.sleep(1.0)
procs.append(subprocess.Popen(["openbox"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
procs.append(subprocess.Popen([sys.executable, os.path.join(AQUI, "sitio", "servidor.py"), str(PUERTO), str(PUERTO_MARCO)], env=env))
time.sleep(0.8)
applog = open(os.path.join(OUT, "app.log"), "w")
app = subprocess.Popen([BIN], env=env, stdout=applog, stderr=subprocess.STDOUT, cwd=OUT)
procs.append(app)


def cola_del_registro(lineas=80):
    """Lo último que escribió la aplicación (el informe de GitHub solo muestra esta salida)."""
    try:
        applog.flush()
        texto = open(os.path.join(OUT, "app.log"), errors="replace").read().splitlines()
    except OSError as e:
        texto = [f"(no se pudo leer app.log: {e})"]
    say(f"\n--- app.log (últimas {min(lineas, len(texto))} de {len(texto)} líneas) ---")
    for linea in texto[-lineas:]:
        say("  " + linea[:600])
    say("--- fin de app.log ---")


sock = None
t0 = time.time()
# La primera vez que arranca WebKit en una máquina fría puede tardar: se espera con paciencia.
while time.time() - t0 < 180 and app.poll() is None:
    try:
        sock = socket.create_connection(("127.0.0.1", CTRL), timeout=1)
        break
    except OSError:
        time.sleep(0.2)
say(f"arranque de la aplicación: {time.time() - t0:.1f} s")
if not sock:
    say("LA APLICACIÓN DE HUMO NO ABRIÓ EL PUERTO DE CONTROL · código de salida:", app.poll())
    say(sh("ps -eo pid,etimes,stat,args | grep -i -E 'humo|webkit|xvfb|openbox' | grep -v grep").stdout)
    say(sh("xwininfo -root -tree | head -40").stdout)
    cola_del_registro(200)
    for p in reversed(procs):
        try:
            p.terminate()
        except Exception:
            pass
    sys.exit(1)
sock.settimeout(40)
rf = sock.makefile("r")


def cmd(c, **kw):
    kw["cmd"] = c
    sock.sendall((json.dumps(kw) + "\n").encode())
    r = json.loads(rf.readline())
    if not r.get("ok"):
        raise RuntimeError(f"{c}: {r}")
    return r["result"]


def js(expr, label="navegador"):
    """Evalúa una expresión dentro de una ventana y devuelve su valor."""
    raw = cmd("js", label=label, expr=expr)
    try:
        return json.loads(raw)
    except Exception:
        return raw


def estado():
    """Estado de la página según el guion inyectado (None si no contesta)."""
    raw = cmd("nav", method="state")
    try:
        return json.loads(json.loads(raw))
    except Exception:
        return None


LOG = []


def sucesos():
    LOG.extend(cmd("events"))
    return len(LOG)


def desde(marca, kind=None, label=None):
    sucesos()
    return [e for e in LOG[marca:] if (kind is None or e["kind"] == kind) and (label is None or e["label"] == label)]


def avisos(marca, tipo=None):
    """Lo que el anfitrión le avisaría al núcleo (BrowserEvent), desde la marca."""
    out = [e["data"]["event"] for e in desde(marca, "host")]
    return [e for e in out if tipo is None or e["type"] == tipo]


def teclas_main(marca):
    return [e["data"]["k"] for e in desde(marca, "key", "main")]


def shot(name):
    if shutil.which("import"):
        sh(f"import -window root {os.path.join(OUT, name + '.png')}")


def wid(title):
    out = sh(f"xdotool search --name '{title}'").stdout.split()
    return out[-1] if out else None


def sin_escapes(texto):
    """xprop escribe los bytes que no son ASCII como «\\302\\267» si no está en UTF-8: se devuelven a letras."""
    crudo = re.sub(rb"\\([0-3][0-7]{2})", lambda m: bytes([int(m.group(1), 8)]), texto.encode("utf-8"))
    return crudo.decode("utf-8", "replace")


assert sin_escapes("Aula Digital \\302\\267 P\\303\\241gina web") == "Aula Digital · Página web" == sin_escapes("Aula Digital · Página web")


def stacking():
    """Orden de apilado (de abajo a arriba) con el título de cada ventana."""
    ids = re.findall(r"0x[0-9a-f]+", sh("xprop -root _NET_CLIENT_LIST_STACKING").stdout)
    out = []
    for i in ids:
        m = re.search(r'= "(.*)"', sh(f"xprop -id {i} _NET_WM_NAME").stdout)
        out.append(sin_escapes(m.group(1)) if m else i)
    return out


def wm_state(title):
    w = wid(title)
    return sh(f"xprop -id {w} _NET_WM_STATE").stdout.strip() if w else "sin ventana"


def active():
    return sin_escapes(sh("xdotool getactivewindow getwindowname").stdout.strip())


def ventanas():
    return [l for l in sh("wmctrl -l").stdout.splitlines() if l.strip()]


def wait(f, t=8.0, step=0.15):
    end = time.time() + t
    v = None
    while time.time() < end:
        try:
            v = f()
            if v:
                return v
        except Exception:
            v = None
        time.sleep(step)
    return v


def png_media(datos):
    """Brillo medio (0 = negro, 1 = blanco) de un PNG RGB de 8 bits. Sin bibliotecas."""
    pos, idat = 8, b""
    while pos < len(datos):
        n, tipo = struct.unpack(">I4s", datos[pos:pos + 8])
        cuerpo = datos[pos + 8:pos + 8 + n]
        pos += 12 + n
        if tipo == b"IHDR":
            w, h, _bits, color = struct.unpack(">IIBB", cuerpo[:10])
        elif tipo == b"IDAT":
            idat += cuerpo
    bpp = {0: 1, 2: 3, 6: 4}[color]
    fila = w * bpp
    raw = zlib.decompress(idat)
    prev, suma, i = bytearray(fila), 0, 0
    for _ in range(h):
        f, cur = raw[i], bytearray(raw[i + 1:i + 1 + fila])
        i += 1 + fila
        for x in range(fila):
            a = cur[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            if f == 1:
                cur[x] = (cur[x] + a) & 255
            elif f == 2:
                cur[x] = (cur[x] + b) & 255
            elif f == 3:
                cur[x] = (cur[x] + ((a + b) >> 1)) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                cur[x] = (cur[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        suma += sum(cur)
        prev = cur
    return suma / (w * h * bpp * 255.0), w, h


EPOCA, NAVEG = 0, 0
PAG = {}


def quiero(place="hidden", url=None, nueva=False, sound=None, cinema=False, zoom=1.0, prueba=False):
    """Lo que el núcleo pediría (BrowserWant). `url`: dirección nueva; `nueva`: otra página (otro epoch).
    `prueba`: el proyector es la misma pantalla de Mi pantalla (modo prueba de la aplicación)."""
    global EPOCA, NAVEG, PAG
    if nueva or not PAG:
        EPOCA += 1
        NAVEG = 0
    if url:
        NAVEG += 1
        PAG = {"epoch": EPOCA, "nav": NAVEG, "url": url}
    monitor = {"x": PX, "y": PY, "w": W, "h": H, "main": prueba} if place == "projected" else None
    return cmd("want", page=PAG, place=place, monitor=monitor, sound=(place == "projected") if sound is None else sound, cinema=cinema, zoom=zoom)


def nada():
    global PAG
    PAG = {}
    return cmd("want", page=None, place="hidden")


def orden(tipo, **kw):
    return cmd("command", type=tipo, **kw)


def ip_local():
    """Dirección de este equipo en la red local (no 127.0.0.1), o None."""
    try:
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        s.connect(("10.255.255.255", 1))
        ip = s.getsockname()[0]
        s.close()
        return None if ip.startswith("127.") else ip
    except OSError:
        return None


def api(nombre, **argumentos):
    """Una orden de Mi pantalla al núcleo de verdad (api::dispatch)."""
    return cmd("api", name=nombre, args=argumentos)


def vista():
    """El estado privado que el núcleo le manda a Mi pantalla (PrivateView)."""
    return cmd("vista")


def publico(marca):
    """Lo último que el núcleo le mandó a la pantalla de alumnos desde la marca (None si nada)."""
    v = [e["data"] for e in desde(marca, "publico")]
    return v[-1] if v else None


def cargada(titulo, t=10.0):
    return wait(lambda: js("document.title") == titulo and js("document.readyState") == "complete", t)


def centro(sel):
    """Centro de un elemento de la página, en coordenadas 0..1 de la ventana."""
    return js("(function(){var r=document.querySelector(%s).getBoundingClientRect();return [(r.left+r.width/2)/innerWidth,(r.top+r.height/2)/innerHeight]})()" % json.dumps(sel))


try:
    time.sleep(1.5)
    say("\n== 1. Monitores que ve Tauri ==")
    mons = cmd("monitors")
    say(json.dumps(mons))
    say("  NO VERIFICABLE AQUÍ: dos monitores (hay", len(mons), "). «Proyectado» = pantalla completa en el único monitor.")
    PX, PY, TX, TY = mons[-1]["x"], mons[-1]["y"], mons[0]["x"], mons[0]["y"]
    say("lo que sabe hacer el anfitrión (caps):", json.dumps(cmd("caps")))

    say("\n== 2. Pantalla de alumnos en el proyector (igual que la aplicación) ==")
    m0 = sucesos()
    cmd("open_audience", x=PX, y=PY, fullscreen=True)
    time.sleep(1.2)
    g = cmd("geom", label="audience")
    say("audience:", json.dumps(g))
    check("audience a pantalla completa en el monitor", g["fullscreen"] and g["x"] == PX and g["w"] == W and g["h"] == H, f'{g["x"]},{g["y"]} {g["w"]}x{g["h"]}')
    marco = wait(lambda: [k for k in [e["data"]["k"] for e in desde(m0, "key")] if k.startswith("MARCO")], 6)
    aula = [e["data"] for e in desde(m0, "aula")]
    say("marco de terceros dentro de la pantalla de alumnos:", marco, "|", json.dumps(aula))
    check("un marco de terceros dentro de «audience» NO puede leer aula:// (misma etiqueta, otro origen)", bool(marco) and "MATERIAL" not in marco[0] and any(a["served"] is False and a["origin"] == SITE for a in aula), marco)
    m = sucesos()
    sh("xdotool key b")
    time.sleep(0.4)
    check("tras abrir el proyector, la tecla B llega a Mi pantalla", teclas_main(m) == ["b"])

    say("\n== 2b. Mi pantalla sigue leyendo los materiales por aula:// (origen exacto, nunca «*») ==")
    m = sucesos()
    js("window.probarAula()", "main")
    r = wait(lambda: js("window.pruebas.aula || null", "main"))
    say("fetch entero y por trozo:", json.dumps(r))
    check("fetch de un material: 200 entero y 206 por trozo, con las cabeceras legibles", bool(r) and r.get("status") == 200 and r.get("bytes") == PDF_BYTES and r.get("parcial") == 206 and r.get("rango") == f"bytes 100-199/{PDF_BYTES}" and r.get("trozo") == 100 and r.get("rangos") == "bytes", r)
    js("window.probarPdf()", "main")
    r = wait(lambda: js("window.pruebas.pdf || null", "main"), 15)
    say("pdf.js (como lo usa la aplicación):", json.dumps(r))
    check("pdf.js abre un PDF de aula:// y lee su última página", bool(r) and r.get("paginas", 0) >= 1 and r.get("letras", 0) > 0, r)
    rangos = [e["data"]["range"] for e in desde(m, "aula") if e["data"]["id"] == "lectura.pdf" and e["data"]["range"]]
    say("  (pdf.js pide el archivo ENTERO, sin Range: el protocolo no manda Content-Length. Peticiones con Range hasta aquí:", rangos, "= la del fetch de arriba)")
    m2 = sucesos()
    js("window.probarVideo()", "main")
    r = wait(lambda: js("window.pruebas.video || null", "main"), 12)
    video = [e["data"] for e in desde(m2, "aula") if e["data"]["id"] == "video.webm"]
    say("<video> de un material:", json.dumps(r), "| peticiones:", json.dumps(video))
    say("  NO VERIFICABLE AQUÍ: WebKitGTK no reproduce video de un protocolo propio (da el mismo error con la cabecera")
    say("  anterior «*»: lo comprobé aparte). En Windows los materiales van por http://aula.localhost. Aquí solo se ve la petición.")
    check("la petición de <video> llega sin origen (no usa CORS), con Range, y se sirve", bool(video) and all(v["served"] and v["origin"] == "" and v["range"] for v in video), video)
    aula = [e["data"] for e in desde(m, "aula")]
    origenes = sorted(set(a["origin"] for a in aula))
    say("orígenes de las peticiones de Mi pantalla:", origenes, "| métodos:", sorted(set(a["method"] for a in aula)), "| peticiones:", len(aula))
    check("todas se sirvieron, y solo al origen de la aplicación (o sin origen: <video>)", all(a["served"] for a in aula) and set(origenes) <= {"", "tauri://localhost"} and "tauri://localhost" in origenes, origenes)

    say("\n== 3. Abrir una página: nace oculta; después, «solo para mí» ==")
    m = sucesos()
    r = quiero("hidden", SITE + "/larga.html")
    say("apply (crear oculta):", json.dumps(r), "← apply no espera a la ventana")
    check("apply vuelve enseguida (no crea la ventana en el hilo que llama)", r["ms"] < 50, r)
    cargada("PAGINA LARGA")
    g = cmd("geom")
    say("navegador recién creado:", json.dumps(g))
    check("la ventana nace oculta", g["exists"] and g["visible"] is False)
    st = wait(lambda: [a for a in avisos(m, "status") if a["value"]["title"] == "PAGINA LARGA" and not a["value"]["loading"]], 6)
    say("aviso de estado al núcleo:", json.dumps(st[-1] if st else None))
    check("el núcleo recibe dirección, título y «ya cargó»", bool(st) and st[-1]["value"]["url"] == SITE + "/larga.html" and st[-1]["value"]["video"] is None)
    quiero("private")
    time.sleep(1.0)
    g = cmd("geom")
    say("navegador (solo para mí):", json.dumps(g))
    check("«solo para mí»: visible, ventana normal, arriba a la derecha de la pantalla del profesor", g["visible"] and not g["fullscreen"] and abs(g["x"] - (TX + W - 1100 - 40)) <= 4 and abs(g["y"] - (TY + 40)) <= 4 and 1100 <= g["w"] <= 1110, f'{g["x"]},{g["y"]} {g["w"]}x{g["h"]}')
    s = estado()
    check("«solo para mí»: sin retener y sin sonido", s and s["hold"] is False and s["sound"] is False and s["clicker"] is False, {k: s[k] for k in ("hold", "sound", "clicker")})
    say("título de la página:", js("document.title"), "· X-Frame-Options: DENY cargada como página principal")
    # El profesor hace clic en Mi pantalla: la ventana «solo para mí» no debe quedar detrás.
    sh(f"xdotool mousemove {TX + 85} {TY + 400} click 1")
    time.sleep(0.5)
    st = stacking()
    say("tras un clic en Mi pantalla · activa:", active(), "| apilado:", st)
    check("«solo para mí» sigue encima de Mi pantalla aunque el foco vuelva a Mi pantalla", st.index(NAV) > st.index(MI) and "Mi pantalla" in active())
    perfil = os.path.join(env["XDG_DATA_HOME"], "app.auladigital.humonavegador", "navegador-web")
    check("el navegador usa su propia carpeta de perfil", os.path.isdir(perfil), perfil)
    ancho = js("innerWidth")
    quiero("private", zoom=1.25)
    z = wait(lambda: abs(js("innerWidth") - ancho / 1.25) < 4 and js("innerWidth"), 4)
    say("tamaño de letra 1.25: ancho de la página", ancho, "→", js("innerWidth"))
    check("el tamaño de letra (zoom) se aplica", bool(z))
    quiero("private", zoom=1.0)
    wait(lambda: abs(js("innerWidth") - ancho) < 4, 4)
    marca = js("window.marca")
    js("(window.scrollTo(0, 1500), 1)")
    js("(document.getElementById('campo').value='escrito por el profesor', 1)")
    shot("3-solo-para-mi")

    say("\n== 4. «Mostrar a los alumnos»: la MISMA ventana pasa al proyector ==")
    m = sucesos()
    quiero("projected")
    time.sleep(1.2)
    g = cmd("geom")
    say("navegador (proyectado):", json.dumps(g))
    check("proyectado: pantalla completa en el monitor del proyector", g["visible"] and g["fullscreen"] and g["x"] == PX and g["w"] == W and g["h"] == H, f'{g["x"]},{g["y"]} {g["w"]}x{g["h"]}')
    ws = wm_state(NAV)
    check("proyectado: siempre encima (estado de la ventana en X11)", "_NET_WM_STATE_ABOVE" in ws and "_NET_WM_STATE_FULLSCREEN" in ws, ws)
    st = stacking()
    say("apilado:", st)
    check("el navegador queda ENCIMA de la pantalla de alumnos", st.index(NAV) > st.index(ALUMNOS))
    same = js("[window.marca, window.scrollY, document.getElementById('campo').value]")
    say("misma página (marca, posición, texto escrito):", same)
    check("es el MISMO documento: marca, posición y texto escrito se conservan", same[0] == marca and abs(same[1] - 1500) < 60 and same[2] == "escrito por el profesor")
    s = estado()
    check("proyectado: con sonido y con las teclas del presentador reservadas", s["sound"] is True and s["hold"] is False and s["clicker"] is True)
    say("ventana activa:", active())
    m = sucesos()
    sh("xdotool key b")
    time.sleep(0.4)
    check("tras proyectar, la tecla B llega a Mi pantalla (foco devuelto)", teclas_main(m) == ["b"])
    shot("4-proyectado")

    say("\n== 5. Botones de Mi pantalla: subir, bajar, rueda y clic sobre la foto, atrás y adelante ==")
    js("(window.scrollTo(0, 0), 1)")
    orden("scroll", pages=0.85)
    y = wait(lambda: abs(js("window.scrollY") - 0.85 * H) < 40 and js("window.scrollY"), 4)
    check("«Bajar» desplaza casi una pantalla", bool(y), js("window.scrollY"))
    orden("scroll", pages=-0.85)
    y = wait(lambda: js("window.scrollY") < 20, 4)
    check("«Subir» vuelve arriba", bool(y), js("window.scrollY"))
    orden("wheel", x=0.5, y=0.5, dy=300)
    y = wait(lambda: abs(js("window.scrollY") - 300) < 20 and js("window.ruedas") == 1, 3)
    check("la rueda sobre la foto desplaza la página (y la página recibe el suceso)", bool(y), [js("window.scrollY"), js("window.ruedas")])
    js("(window.scrollTo(0, 0), 1)")
    time.sleep(0.3)
    x, y = centro("#boton")
    orden("click", x=x, y=y)
    r = wait(lambda: js("document.getElementById('boton').textContent") == "CLIC 1" and js("[document.getElementById('boton').textContent, document.getElementById('trusted').textContent]"), 3)
    say("clic sobre la foto en el botón:", r)
    check("el clic por coordenadas llega al botón (sintético: isTrusted = false)", bool(r) and r[1] == "false", r)
    n0 = len(ventanas())
    x, y = centro("#blank")
    orden("click", x=x, y=y)
    u = wait(lambda: "via=blank" in (js("location.href") or "") and js("location.href"))
    check("un enlace que pide ventana nueva se abre en la misma vista", bool(u) and len(ventanas()) == n0, u)
    m = sucesos()
    orden("back")
    cargada("PAGINA LARGA")
    st = wait(lambda: [a for a in avisos(m, "status") if a["value"]["title"] == "PAGINA LARGA" and a["value"]["canForward"]], 5)
    say("tras «Atrás»:", json.dumps(st[-1]["value"] if st else avisos(m, "status")[-1:]))
    check("«Atrás» usa el historial real y el núcleo sabe que ahora se puede ir adelante", bool(st) and st[-1]["value"]["canBack"] is False)
    orden("forward")
    u = wait(lambda: "via=blank" in (js("location.href") or ""))
    check("«Adelante» vuelve a la segunda página", bool(u), js("location.href"))
    orden("back")
    cargada("PAGINA LARGA")
    x, y = centro("#abrir")
    orden("click", x=x, y=y)
    u = wait(lambda: "via=open" in (js("location.href") or "") and js("location.href"))
    check("window.open se abre en la misma vista", bool(u) and len(ventanas()) == n0, u)
    orden("back")
    cargada("PAGINA LARGA")
    # Sin pasar por el guion: un formulario que pide ventana nueva (lo decide el manejador nativo).
    js("(function(){var f=document.createElement('form');f.action='/pagina2.html';f.target='_blank';var i=document.createElement('input');i.name='via';i.value='nativo';f.appendChild(i);document.body.appendChild(f);f.submit();return 1})()")
    u = wait(lambda: "via=nativo" in (js("location.href") or "") and js("location.href"), 4)
    say("formulario con target=_blank enviado por guion:", u or "(el motor bloqueó la ventana emergente)", "| ventanas:", len(ventanas()))
    check("una ventana nueva pedida sin pasar por el guion tampoco se crea", len(ventanas()) == n0)
    if u:
        orden("back")
        cargada("PAGINA LARGA")

    say("\n== 6. Foto de lo proyectado para Mi pantalla ==")
    m = sucesos()
    js("(window.scrollTo(0, 400), 1)")
    f = wait(lambda: avisos(m, "preview"), 5)
    r = cmd("preview", path=os.path.join(OUT, "6-foto.png"))
    say("foto:", json.dumps(r), "| avisos «hay foto nueva»:", len(avisos(m, "preview")))
    check("mientras está proyectado hay foto (PNG) y el núcleo recibe el aviso", bool(f) and (r["bytes"] or 0) > 1000 and r["png"] is True, r)
    time.sleep(1.5)
    m = sucesos()
    time.sleep(1.5)
    check("con la página quieta no se avisan fotos repetidas", len(avisos(m, "preview")) == 0, len(avisos(m, "preview")))
    js("window.probarFoto()", "main")
    r = wait(lambda: js("window.pruebas.foto || null", "main"), 6)
    say("Mi pantalla lee aula://localhost/~navegador:", json.dumps(r))
    check("Mi pantalla recibe la foto (fetch 200 y <img>)", bool(r) and r.get("status") == 200 and r.get("tipo") == "image/png" and r.get("img") is True and r.get("ancho", 0) > 100, r)

    say("\n== 7. El profesor hace clic con el ratón DENTRO de la página proyectada ==")
    js("(window.scrollTo(0, 0), 1)")
    m = sucesos()
    sh(f"xdotool mousemove {PX + 800} {PY + 600} click 1")
    time.sleep(0.6)
    say("ventana activa:", active(), "| isTrusted:", js("document.getElementById('trusted').textContent"))
    check("el clic real da el foco al navegador", "Página web" in active())
    sh("xdotool key b")
    time.sleep(0.2)
    sh("xdotool key Next")
    time.sleep(0.2)
    sh("xdotool key Prior")
    nk = wait(lambda: len(avisos(m, "key")) >= 3 and [a["value"] for a in avisos(m, "key")], 3) or [a["value"] for a in avisos(m, "key")]
    say("teclas reservadas que recibe el núcleo:", nk, "| teclas que vio Mi pantalla:", teclas_main(m), "| posición:", js("window.scrollY"))
    check("con el foco en la página, B / AvPág / RePág llegan al núcleo", nk == ["blank", "next", "prev"])
    check("AvPág no desplazó la página proyectada (la consume el guion)", js("window.scrollY") == 0)
    m = sucesos()
    js("(document.getElementById('campo').value='', document.getElementById('campo').focus(), 1)")
    sh("xdotool type 'bebe.'")
    time.sleep(0.9)
    check("al escribir en un campo, la b y el punto se escriben y no ocultan", js("document.getElementById('campo').value") == "bebe." and avisos(m, "key") == [], js("document.getElementById('campo').value"))
    st = wait(lambda: [a for a in avisos(m, "status") if a["value"]["editing"]], 3)
    check("el núcleo sabe que el profesor está escribiendo en la página", bool(st))
    time.sleep(5.5)
    check("mientras escribe en un campo, el foco NO se le quita", "Página web" in active(), active())
    js("(document.activeElement.blur(), 1)")
    t0 = time.time()
    v = wait(lambda: "Mi pantalla" in active(), 9, 0.25)
    say("el foco volvió solo a Mi pantalla a los %.1f s de dejar la página" % (time.time() - t0))
    m = sucesos()
    sh("xdotool key b")
    time.sleep(0.4)
    check("sin actividad en la página, el teclado vuelve solo a Mi pantalla", bool(v) and teclas_main(m) == ["b"], active())
    # En «solo para mí» AvPág / RePág son del profesor: desplazan la página.
    quiero("private")
    time.sleep(1.0)
    m = sucesos()
    sh(f"xdotool mousemove {TX + W - 600} {TY + 500} click 1")
    time.sleep(0.5)
    sh("xdotool key Next")
    time.sleep(0.6)
    y = js("window.scrollY")
    sh("xdotool key b")
    nk = wait(lambda: [a["value"] for a in avisos(m, "key")], 2) or []
    say("«solo para mí» · activa:", active(), "| tras AvPág, posición:", y, "| teclas al núcleo:", nk)
    check("«solo para mí»: AvPág desplaza la página y no pasa de punto; B sigue ocultando", y > 100 and nk == ["blank"], [y, nk])
    r = cmd("preview")
    check("fuera del proyector no hay foto", r["bytes"] is None, r)

    say("\n== 8. Video que arranca solo con sonido: retenido hasta mostrarlo ==")
    m = sucesos()
    quiero("hidden", SITE + "/incrustado.html")
    cargada("VIDEO INCRUSTADO")
    time.sleep(2.0)
    s = estado()
    say("oculto 2 s después de cargar:", json.dumps({k: s[k] for k in ("hold", "sound", "blocked", "video")}))
    say("sucesos del <video>:", js("window.sucesos"), "intentos de play():", js("window.intentos"))
    check("oculto: el video que arranca solo queda en 0 s, pausado y callado", s["video"] and s["video"]["paused"] and s["video"]["t"] < 0.3 and s["video"]["muted"], s["video"])
    quiero("private")
    time.sleep(1.8)
    s = estado()
    say("solo para mí:", json.dumps(s["video"]))
    check("«solo para mí»: se reproduce pero SIN sonido", s["video"] and not s["video"]["paused"] and s["video"]["muted"] and s["video"]["t"] > 0.3, s["video"])
    js("(document.getElementById('v').muted=false, 1)")
    time.sleep(0.4)
    check("la página no puede quitar el silencio por su cuenta", estado()["video"]["muted"] is True)
    shot("8a-video-solo-para-mi")
    quiero("projected", cinema=True)
    time.sleep(1.8)
    s = estado()
    say("proyectado + solo el video:", json.dumps({k: s[k] for k in ("hold", "sound", "cinema", "video")}))
    check("proyectado: con sonido y en modo «solo el video»", s["video"] and not s["video"]["muted"] and not s["video"]["paused"] and s["cinema"], s["video"])
    r = js("(function(){var b=document.getElementById('v').getBoundingClientRect();return [Math.round(b.width),Math.round(b.height),innerWidth,innerHeight,getComputedStyle(document.getElementById('aviso')).visibility,getComputedStyle(document.getElementById('cab')).visibility]})()")
    say("tamaño del video / ventana / aviso de inicio de sesión / cabecera:", r)
    check("«solo el video» llena la ventana y oculta el aviso y la cabecera", r[0] == r[2] and r[1] == r[3] and r[4] == "hidden" and r[5] == "hidden", r)
    shot("8b-video-proyectado-cine")
    time.sleep(0.8)
    r = cmd("preview", path=os.path.join(OUT, "8c-foto-video.png"))
    media = png_media(open(os.path.join(OUT, "8c-foto-video.png"), "rb").read()) if r["bytes"] else (0, 0, 0)
    say("foto con el video en marcha:", json.dumps(r), "| brillo medio (0 = negro): %.3f · %dx%d" % media)
    check("la foto incluye el cuadro del video (no sale negra)", (r["bytes"] or 0) > 1000 and media[0] > 0.05, media)
    m = sucesos()
    time.sleep(3.2)
    tiempos = [a["value"]["video"]["t"] for a in avisos(m, "status") if a["value"]["video"]]
    say("avisos de tiempo en 3,2 s de reproducción:", tiempos)
    check("el tiempo del video se avisa más o menos una vez por segundo", 2 <= len(tiempos) <= 5 and tiempos == sorted(tiempos), tiempos)
    orden("video", action="pause")
    orden("video", action="seek", value=8)
    orden("video", action="volume", value=0.3)
    s = wait(lambda: (lambda v: v["paused"] and abs(v["t"] - 8) < 0.5 and abs(v["vol"] - 0.3) < 0.01 and v)(estado()["video"]), 3)
    say("pausar, ir a 8 s, volumen 0,3:", json.dumps(s or estado()["video"]))
    check("pausa, salto y volumen obedecen", bool(s))
    orden("video", action="seek_by", value=-3)
    s = wait(lambda: abs(estado()["video"]["t"] - 5) < 0.5, 3)
    check("«10 s atrás / adelante» (salto relativo) obedece", bool(s), estado()["video"]["t"])
    m = sucesos()
    orden("video", action="play")
    s = wait(lambda: (lambda v: not v["paused"] and v["t"] > 5.3 and v)(estado()["video"]), 4)
    check("«Reproducir» obedece", bool(s), estado()["video"])
    st = wait(lambda: [a for a in avisos(m, "status") if a["value"]["video"] and not a["value"]["video"]["paused"]], 3)
    check("el núcleo ve el video andando", bool(st))

    say("\n== 9. Tecla B: ocultar ya y callar; volver a mostrar ==")
    m9 = sucesos()
    t0 = time.time()
    r = quiero("hidden", cinema=True)
    while cmd("geom")["visible"] and time.time() - t0 < 3:
        pass
    ms = (time.time() - t0) * 1000
    say("tiempo hasta que la ventana deja de ser visible (incluye ida y vuelta por TCP): %.0f ms" % ms)
    time.sleep(0.3)
    g = cmd("geom")
    shot("9a-oculto")
    check("B: deja de haber foto (lo oculto no se fotografía)", cmd("preview")["bytes"] is None)
    time.sleep(1.0)
    a = estado()["video"]
    time.sleep(1.0)
    b = estado()["video"]
    say("video oculto (dos lecturas con 1 s):", json.dumps(a), json.dumps(b))
    check("B: la ventana desaparece enseguida", g["visible"] is False and ms < 500, "%.0f ms" % ms)
    check("B: el video queda pausado y callado mientras está oculto", a["paused"] and b["paused"] and a["t"] == b["t"] and a["muted"], [a["t"], b["t"]])
    check("B: la página sigue viva (no se destruyó la ventana)", cmd("geom")["exists"] and avisos(m9, "failed") == [])
    say("apilado visible:", stacking(), "| audience visible:", cmd("geom", label="audience")["visible"])
    quiero("projected", cinema=True)
    time.sleep(1.6)
    c = estado()["video"]
    say("al volver a mostrar:", json.dumps(c))
    check("al quitar B sigue donde iba, reproduciendo y con sonido", not c["paused"] and not c["muted"] and a["t"] <= c["t"] <= a["t"] + 3, [a["t"], c["t"]])
    f = wait(lambda: cmd("preview")["bytes"], 4)
    check("al quitar B vuelve a haber foto para Mi pantalla", bool(f), cmd("preview"))
    g = cmd("geom")
    check("vuelve a pantalla completa y encima", g["fullscreen"] and "_NET_WM_STATE_ABOVE" in wm_state(NAV) and g["x"] == PX, json.dumps(g))
    # Algo saca la ventana de la pantalla completa (en Windows, una página que sale de SU pantalla completa).
    sh(f"wmctrl -r '{NAV}' -b remove,fullscreen")
    fuera = wait(lambda: cmd("geom")["fullscreen"] is False, 1.5, 0.05)
    otra_vez = wait(lambda: cmd("geom")["fullscreen"] is True, 5)
    check("si la ventana proyectada pierde la pantalla completa, la aplicación la repone", bool(otra_vez), f"salió: {bool(fuera)}")

    say("\n== 9b. «Traer a mi pantalla» y modo prueba (una sola pantalla) ==")
    quiero("private", cinema=True)
    time.sleep(1.2)
    g = cmd("geom")
    c = estado()["video"]
    say("de proyectado a «solo para mí»:", json.dumps(g), "| video:", json.dumps({k: c[k] for k in ("t", "paused", "muted")}))
    check("«Traer a mi pantalla»: ventana normal arriba a la derecha, el video sigue pero sin sonido", g["visible"] and not g["fullscreen"] and abs(g["x"] - (TX + W - 1100 - 40)) <= 4 and abs(g["y"] - (TY + 40)) <= 4 and 1100 <= g["w"] <= 1110 and not c["paused"] and c["muted"], f'{g["x"]},{g["y"]} {g["w"]}x{g["h"]}')
    cmd("open_audience", x=PX, y=PY, fullscreen=False)
    time.sleep(0.8)
    quiero("projected", cinema=True, prueba=True)
    time.sleep(1.2)
    g, a = cmd("geom"), cmd("geom", label="audience")
    st = stacking()
    say("modo prueba · navegador:", json.dumps(g), "| alumnos:", json.dumps(a), "| apilado:", st)
    check("modo prueba: sin pantalla completa, justo encima de la ventana de alumnos", g["visible"] and not g["fullscreen"] and abs(g["x"] - a["x"]) <= 4 and abs(g["y"] - a["y"]) <= 4 and abs(g["w"] - a["w"]) <= 4 and st.index(NAV) > st.index(ALUMNOS), f'{g["x"]},{g["y"]} {g["w"]}x{g["h"]} / {a["x"]},{a["y"]} {a["w"]}x{a["h"]}')
    cmd("open_audience", x=PX, y=PY, fullscreen=True)
    time.sleep(0.8)
    quiero("projected", cinema=True)
    time.sleep(1.0)
    g = cmd("geom")
    check("de vuelta al proyector: pantalla completa", g["fullscreen"] and g["w"] == W, json.dumps(g))

    say("\n== 10. «Reproducir» con la página cerrada: abrir proyectado + reproducir, de un solo clic ==")
    nada()
    wait(lambda: not cmd("geom")["exists"], 4)
    # El núcleo manda la orden justo después de pedir la página: el documento todavía no existe.
    quiero("projected", SITE + "/clic.html", nueva=True, cinema=True)
    orden("video", action="play")
    s = wait(lambda: (lambda e: e and e["video"] and not e["video"]["paused"] and e["cinema"] and e)(estado()), 10)
    say("reproductor que no crea el <video> hasta pulsar su botón:", json.dumps({k: s[k] for k in ("cinema", "video", "played")}) if s else estado(), "| clics de arranque:", js("window.clics"))
    check("la orden no se pierde: el clic central crea el video y arranca con sonido, en modo cine", bool(s) and not s["video"]["muted"] and js("window.clics") == 1, s and s["video"])

    say("\n== 10b. «Solo el video» en una página con CSP estricta (style-src 'self' + Trusted Types) ==")
    quiero("projected", SITE + "/estricta.html", cinema=True)
    cargada("VIDEO CSP ESTRICTA")
    time.sleep(1.5)
    r = js("(function(){var b=document.getElementById('v').getBoundingClientRect();return [Math.round(b.width),Math.round(b.height),innerWidth,innerHeight,getComputedStyle(document.getElementById('aviso')).visibility]})()")
    s = estado()
    say("tamaño video / ventana / aviso:", r, "| video:", json.dumps(s["video"]), "| avisos de CSP en la página:", js("window.csp"))
    check("modo cine también con CSP estricta (hoja de estilos construida), sin romper la CSP", r[0] == r[2] and r[1] == r[3] and r[4] == "hidden" and not s["video"]["paused"] and js("window.csp") == [], r)

    say("\n== 10c. El video termina en modo «solo el video»: nada más arranca solo ==")
    quiero("projected", SITE + "/lista.html", cinema=True)
    cargada("LISTA DE VIDEOS")
    orden("video", action="play")
    wait(lambda: (lambda e: e["video"] and not e["video"]["paused"])(estado()), 5)
    m = sucesos()
    orden("video", action="seek", value=10.6)
    wait(lambda: js("window.siguientes") >= 2, 8)
    time.sleep(1.0)
    s = estado()
    r = js("[window.siguientes, document.getElementById('v').paused, document.getElementById('otro').paused, document.getElementById('otro').currentTime, window.sucesos]")
    say("la página intentó seguir sola", r[0], "veces | principal pausado:", r[1], "| «siguiente» pausado:", r[2], "en", r[3], "s | sucesos:", r[4][-6:])
    say("estado:", json.dumps({k: s[k] for k in ("end", "playing", "video")}))
    check("al terminar, la lista NO pasa al siguiente ni se repite sola", r[0] >= 2 and r[1] is True and r[2] is True and r[3] == 0 and s["end"][0] is True and s["playing"] == 0, r[:4])
    fin = [a for a in avisos(m, "status") if a["value"]["video"] and a["value"]["video"]["ended"]]
    check("el núcleo recibe «el video terminó»", bool(fin), avisos(m, "status")[-1:])
    m = sucesos()
    orden("video", action="play")
    s = wait(lambda: (lambda e: e["video"] and not e["video"]["paused"] and e["end"][0] is False and e)(estado()), 5)
    check("«Reproducir» lo vuelve a arrancar", bool(s) and js("document.getElementById('otro').paused") is True, s and s["video"])
    orden("video", action="pause")

    say("\n== 10d. Reproductor de OTRO sitio dentro de un marco: obedece lo mismo ==")
    marco = lambda: js("window.marco")
    m = sucesos()
    quiero("hidden", SITE + "/marcos.html", nueva=True)
    cargada("PAGINA CON REPRODUCTOR DE OTRO SITIO")
    wait(lambda: marco(), 5)
    time.sleep(1.8)
    k = marco()
    say("oculto: el reproductor del marco dice", json.dumps({x: k[x] for x in ("t", "paused", "muted")}))
    check("oculto: el video del marco (que arranca solo) queda en 0 s, pausado", k["paused"] and k["t"] < 0.3, k)
    quiero("private")
    k = wait(lambda: (lambda k: not k["paused"] and k["t"] > 0.4 and k)(marco()), 5)
    s = estado()
    say("solo para mí: marco", json.dumps(k and {x: k[x] for x in ("t", "paused", "muted")}), "| estado de la página:", json.dumps(s["video"]))
    check("«solo para mí»: el video del marco se reproduce SIN sonido", bool(k) and k["muted"] is True)
    check("la página principal informa el video del marco", s["video"] and s["video"].get("inFrame") is True and not s["video"]["paused"], s["video"])
    st = wait(lambda: [a for a in avisos(m, "status") if a["value"]["video"] and not a["value"]["video"]["paused"]], 3)
    check("el núcleo ve el video del marco", bool(st))
    # Clic sobre la foto en un botón que está DENTRO del marco.
    r = js("(function(){var r=document.getElementById('marco').getBoundingClientRect();return [r.left,r.top,innerWidth,innerHeight]})()")
    orden("click", x=(r[0] + 40) / r[2], y=(r[1] + 245) / r[3])
    k = wait(lambda: marco()["n"] == 1, 3)
    check("el clic por coordenadas llega a un botón dentro del marco", bool(k), marco()["n"])
    # Teclas con el foco dentro del marco (clic real del ratón sobre el video del marco).
    g = cmd("geom")
    m = sucesos()
    sh(f"xdotool mousemove {g['x'] + 220} {g['y'] + 200} click 1")
    time.sleep(0.5)
    sh("xdotool key b")
    nk = wait(lambda: [a["value"] for a in avisos(m, "key")], 3) or []
    say("clic real dentro del marco · activa:", active(), "| teclas al núcleo:", nk, "| teclas que vio el reproductor:", marco()["teclas"])
    check("con el foco dentro del marco, B llega al núcleo (y el reproductor no la ve)", nk == ["blank"] and marco()["teclas"] == [], [nk, marco()["teclas"]])
    quiero("projected", cinema=True)
    time.sleep(1.8)
    k = marco()
    r = js("(function(){var b=document.getElementById('marco').getBoundingClientRect();return [Math.round(b.width),Math.round(b.height),innerWidth,innerHeight,getComputedStyle(document.getElementById('cab')).visibility]})()")
    say("proyectado + solo el video · marco:", r, "| dentro:", json.dumps({x: k[x] for x in ("ancho", "alto", "vw", "vh", "barra", "muted", "paused")}))
    check("«solo el video»: el marco llena la ventana y, dentro, el video llena el marco", r[0] == r[2] and r[1] == r[3] and r[4] == "hidden" and k["ancho"] == k["vw"] and k["alto"] == k["vh"] and k["barra"] == "hidden", r)
    check("proyectado: el video del marco suena", k["muted"] is False and k["paused"] is False, k)
    orden("video", action="pause")
    orden("video", action="seek", value=5)
    orden("video", action="volume", value=0.4)
    k = wait(lambda: (lambda k: k["paused"] and abs(k["t"] - 5) < 0.5 and abs(k["vol"] - 0.4) < 0.01 and k)(marco()), 4)
    say("pausar, ir a 5 s, volumen 0,4 → marco:", json.dumps(k and {x: k[x] for x in ("t", "paused", "vol")}) if k else marco())
    check("pausa, salto y volumen llegan al video del marco", bool(k))
    orden("video", action="play")
    k = wait(lambda: (lambda k: not k["paused"] and k["t"] > 5.3 and k)(marco()), 4)
    check("«Reproducir» llega al video del marco", bool(k), marco())
    m = sucesos()
    sh(f"xdotool mousemove {PX + 800} {PY + 450} click 1")
    time.sleep(0.5)
    sh("xdotool key Next")
    nk = wait(lambda: [a["value"] for a in avisos(m, "key")], 3) or []
    check("proyectado, con el foco dentro del marco: AvPág llega al núcleo", nk == ["next"], nk)
    cmd("focus", label="main")
    quiero("hidden", cinema=True)
    k = wait(lambda: marco()["paused"], 3)
    time.sleep(0.6)
    a = marco()["t"]
    time.sleep(0.8)
    check("B: el video del marco se pausa y no avanza", bool(k) and marco()["t"] == a, [a, marco()["t"]])
    quiero("projected", cinema=True)
    k = wait(lambda: (lambda k: not k["paused"] and not k["muted"] and k)(marco()), 4)
    check("al quitar B, el video del marco sigue con sonido", bool(k), marco())
    quiero("projected", SITE + "/marcos.html?grande=1&pagina=reproductor-clic.html", cinema=True)
    orden("video", action="play")
    k = wait(lambda: (lambda k: k and k.get("hay") and k["paused"] is False and k)(marco()), 10)
    say("reproductor con botón dentro de un marco:", json.dumps(k or marco()))
    check("el clic de arranque llega al marco: crea el video y lo reproduce (un solo clic)", bool(k) and k["clics"] == 1 and k["muted"] is False, k)

    say("\n== 11. Página hostil: IPC, materiales, dirección de la aplicación, órdenes al guion ==")
    m = sucesos()
    quiero("projected", SITE + "/ataque.html", nueva=True)
    wait(lambda: js("document.title") == "ATAQUE-LISTO", 10)
    r = js("window.resultado")
    say(json.dumps(r, ensure_ascii=False))
    aula = desde(m, "aula", "navegador")
    say("protocolo aula:", json.dumps([e["data"] for e in aula]))
    check("invoke rechazado por los permisos de Tauri", str(r.get("invoke", "")).startswith("RECHAZADO"))
    check("aula:// niega los materiales y la foto al navegador", len(aula) >= 2 and all(e["data"]["served"] is False for e in aula) and "MATERIAL" not in json.dumps(r) and "200" not in r.get("foto", ""))
    time.sleep(0.6)
    check("la página no puede dar órdenes al guion (sin la clave) ni fingir teclas del presentador", r.get("sinClave") == "null" and avisos(m, "key") == [] and estado()["sound"] is True, [r.get("sinClave"), avisos(m, "key")])
    m = sucesos()
    js("(location.href='tauri://localhost/index.html', 1)")
    b = wait(lambda: avisos(m, "blocked"), 3)
    say("intento de ir a la aplicación:", json.dumps(b), "| dirección:", js("location.href"))
    check("ir a tauri://localhost se bloquea y el núcleo recibe el aviso", bool(b) and b[0]["value"] == "address" and "ataque" in js("location.href"))
    time.sleep(3.2)
    m = sucesos()
    js(f"(location.href='http://localhost:{PUERTO}/larga.html', 1)")
    b = wait(lambda: avisos(m, "blocked"), 3)
    check("ir a este mismo equipo por nombre (localhost) también se bloquea", bool(b) and "ataque" in js("location.href"), js("location.href"))

    say("\n== 11b. Descargas, permisos y una página que no carga ==")
    m = sucesos()
    quiero("projected", SITE + "/descarga.html")
    cargada("PAGINA CON DESCARGA")
    sh(f"xdotool mousemove {PX + 400} {PY + 200} click 1")
    b = wait(lambda: [a for a in avisos(m, "blocked") if a["value"] == "download"], 5)
    time.sleep(1.0)
    bajados = [os.path.join(d, f) for d, _, fs in os.walk(home) for f in fs if "descarga" in f]
    say("aviso:", json.dumps(b), "| archivos descargados:", bajados, "| título:", js("document.title"))
    check("la descarga se rechaza, no queda ningún archivo y el núcleo recibe el aviso", bool(b) and bajados == [], bajados)
    cmd("focus", label="main")
    quiero("projected", SITE + "/permiso.html")
    cargada("PAGINA QUE PIDE PERMISOS")
    p = wait(lambda: js("window.permiso"), 7)
    say("ubicación:", p, "| avisos del sistema:", js("window.avisos"), "| ventanas:", len(ventanas()))
    check("la ubicación se niega sin preguntar", str(p).startswith("NEGADO"), p)
    m = sucesos()
    quiero("projected", "http://127.0.0.1:18599/no-hay-nadie")
    f = wait(lambda: avisos(m, "failed"), 8)
    say("dirección que no responde:", json.dumps(f))
    check("una página que no carga se avisa al núcleo como fallo (una sola vez)", bool(f) and f[0]["value"] in ("not_found", "offline", "other") and len(avisos(m, "failed")) == 1, f)
    quiero("hidden")  # lo que haría el núcleo con el fallo
    time.sleep(0.3)
    quiero("projected", SITE + "/pagina2.html")  # «Reintentar» con una dirección buena
    check("después del fallo se puede abrir otra dirección en la misma ventana", bool(cargada("PAGINA 2")) and cmd("geom")["visible"])

    say("\n== 12. Página con beforeunload: la aplicación puede cambiarla ==")
    quiero("projected", SITE + "/salir.html")
    cargada("NO ME DEJES")
    sh(f"xdotool mousemove {PX + 100} {PY + 140} click 1")  # gesto real: activa beforeunload
    time.sleep(0.5)
    cmd("focus", label="main")
    quiero("projected", SITE + "/pagina2.html")
    u = cargada("PAGINA 2", 5)
    shot("12-beforeunload")
    check("ir a otra dirección no queda bloqueado por un «¿salir de la página?»", bool(u), js("document.title"))

    say("\n== 13. El profesor cierra la ventana del navegador (X / Alt+F4) ==")
    quiero("private")
    time.sleep(0.8)
    m = sucesos()
    sh(f"wmctrl -c '{NAV}'")
    c = wait(lambda: avisos(m, "closed"), 4)
    evs = [(e["kind"], e["label"]) for e in desde(m) if e["kind"] in ("close-requested", "destroyed")]
    say("sucesos:", evs, "| existe:", cmd("geom")["exists"], "| aviso al núcleo:", json.dumps([e["data"] for e in desde(m, "host")]))
    check("al cerrarla, el núcleo recibe «cerrada» (con el epoch de esa página)", bool(c) and not cmd("geom")["exists"] and desde(m, "host")[-1]["data"]["epoch"] == EPOCA)
    nada()

    say("\n== 14. Se destruye la pantalla de alumnos con el navegador proyectado ==")
    quiero("projected", SITE + "/larga.html", nueva=True)
    cargada("PAGINA LARGA")
    time.sleep(0.8)
    cmd("destroy", label="audience")
    time.sleep(0.6)
    g = cmd("geom")
    say("navegador tras destruir audience:", json.dumps(g))
    say("(sin ventana dueña, el navegador sigue vivo: es el NÚCLEO quien lo oculta → apply hidden)")
    quiero("hidden")
    check("ocultar funciona aunque no exista la pantalla de alumnos", wait(lambda: cmd("geom")["visible"] is False, 2))

    say("\n== 15. Cerrar la página: destruir y volver a crear ==")
    m = sucesos()
    nada()
    gone = wait(lambda: not cmd("geom")["exists"], 4)
    time.sleep(0.6)
    check("sin página, la ventana se destruye (y no se avisa «cerrada»: la cerró la aplicación)", bool(gone) and avisos(m, "closed") == [])
    quiero("private", SITE + "/pagina2.html", nueva=True)
    check("se puede volver a crear con la misma etiqueta", bool(cargada("PAGINA 2")))
    js("(location.href='/larga.html', 1)")
    cargada("PAGINA LARGA")
    marca = js("window.marca")
    m = sucesos()
    # Otra página sin pasar por «sin página»: ventana nueva, con el historial limpio.
    quiero("private", SITE + "/larga.html", nueva=True)
    otra = wait(lambda: js("window.marca") not in (None, marca) and js("document.readyState") == "complete", 8)
    st = wait(lambda: [a for a in avisos(m, "status") if not a["value"]["loading"]], 5)
    say("página nueva:", json.dumps(st[-1]["value"] if st else None), "| avisos «cerrada»:", avisos(m, "closed"))
    check("otra página (otro epoch) = ventana nueva: sin historial de la anterior", bool(otra) and bool(st) and st[-1]["value"]["canBack"] is False and avisos(m, "closed") == [])

    say("\n== 16. «Borrar lo que recuerda el navegador de la clase» ==")
    quiero("private", SITE + "/almacen.html", nueva=True)
    cargada("PAGINA QUE RECUERDA")
    orden("reload")
    v = wait(lambda: js("window.visitas") == 2 and js("[window.visitas, window.cuenta]"), 6)
    say("segunda visita:", v)
    check("la página recuerda (perfil propio y persistente)", bool(v) and v[1] == "abierta", js("[window.visitas, window.cuenta]"))
    nada()
    wait(lambda: not cmd("geom")["exists"], 4)
    t0 = time.time()
    r = cmd("clear")
    say("borrar: %s en %.1f s | ventanas: %d" % (r, time.time() - t0, len(ventanas())))
    quiero("private", SITE + "/almacen.html", nueva=True)
    cargada("PAGINA QUE RECUERDA")
    v = js("[window.visitas, window.cuenta]")
    say("después de borrar:", v)
    check("después de borrar, la página no recuerda nada", r is True and v == [1, None], v)

    say("\n== 16b. Con el NÚCLEO de verdad (aula-core) conectado al anfitrión, como en la aplicación ==")
    nada()
    wait(lambda: not cmd("geom")["exists"], 4)
    ip = ip_local()
    if not ip:
        say("  NO VERIFICABLE AQUÍ: este equipo no tiene una dirección de red que no sea 127.0.0.1 (el núcleo no deja abrir este mismo equipo).")
    else:
        RED = f"http://{ip}:{PUERTO}"
        v = cmd("nucleo")
        say("sitio de prueba para el núcleo:", RED, "| lo que sabe hacer el navegador según el núcleo:", json.dumps(v["browserCaps"]))
        check("el núcleo ve el navegador de la clase de la aplicación", v["browserCaps"] == {"preview": True, "realInput": False} and v["browser"] is None, v["browserCaps"])
        pagina = api("resources.addLink", title="Señales de tránsito", url=RED + "/larga.html")
        video = api("resources.addLink", title="Video de otra plataforma", url=RED + "/incrustado.html", linkOpts={"mode": "video"})
        say("enlaces:", json.dumps(pagina["linkInfo"]), "|", json.dumps(video["linkInfo"]))
        clase = api("classes.create", title="Clase de humo", templateId="builtin:empty")
        for r in (pagina, video):
            api("items.add", blockId=clase["blocks"][0]["id"], itemType="resource", refId=r["id"])
        api("projection.open", monitorId="proyector")
        time.sleep(1.0)
        api("classroom.start", classId=clase["id"])
        m = sucesos()
        api("classroom.show")
        time.sleep(0.6)
        st = publico(m)["stage"]
        say("pantalla de alumnos al entrar al punto:", json.dumps(st, ensure_ascii=False))
        check("al entrar al punto NO se abre nada: los alumnos ven la tarjeta «en espera»", st["type"] == "web_page" and st["state"] == "waiting" and st["site"] == ip and not cmd("geom")["exists"], st)

        m = sucesos()
        api("browser.open", place="private")
        b = wait(lambda: (lambda b: b and b["title"] == "PAGINA LARGA" and not b["loading"] and b)(vista()["browser"]), 10)
        g = cmd("geom")
        say("«Ver solo yo» → núcleo:", json.dumps({k: b[k] for k in ("place", "url", "title", "site", "canBack", "error")}) if b else vista()["browser"], "| ventana:", json.dumps(g))
        check("«Ver solo yo»: el núcleo comprueba la conexión, la ventana se abre en la pantalla del profesor y el núcleo recibe el título", bool(b) and b["place"] == "private" and g["visible"] and not g["fullscreen"], b and b["place"])
        pub = publico(m)
        check("la pantalla de alumnos no se entera («solo para mí» es privado)", pub is None or pub["stage"]["state"] == "waiting", pub and pub["stage"])

        m = sucesos()
        api("browser.place", place="students")
        time.sleep(1.4)
        g, b, st = cmd("geom"), vista()["browser"], stacking()
        pub = publico(m)
        say("«Mostrar a los alumnos» → ventana:", json.dumps(g), "| núcleo:", b["place"], "| alumnos:", json.dumps(pub and pub["stage"], ensure_ascii=False))
        check("«Mostrar a los alumnos»: pantalla completa encima de la pantalla de alumnos", g["fullscreen"] and g["w"] == W and st.index(NAV) > st.index(ALUMNOS) and b["place"] == "projected", st)
        check("a los alumnos solo les llega el título del material, el sitio y el estado (ni la dirección ni el título de la página)", bool(pub) and pub["stage"]["state"] == "showing" and "larga" not in json.dumps(pub) and "PAGINA" not in json.dumps(pub), pub and pub["stage"])
        rev = wait(lambda: vista()["browser"]["previewRev"] > 0 and vista()["browser"]["previewRev"], 5)
        js("window.probarFoto()", "main")
        r = wait(lambda: js("window.pruebas.foto || null", "main"), 6)
        say("foto: previewRev =", rev, "| Mi pantalla la lee por el núcleo:", json.dumps(r))
        check("la foto llega a Mi pantalla por el núcleo (serve_resource_to)", bool(rev) and bool(r) and r.get("status") == 200 and r.get("img") is True, r)

        m = sucesos()
        t0 = time.time()
        api("classroom.blank")
        while cmd("geom")["visible"] and time.time() - t0 < 3:
            pass
        ms = (time.time() - t0) * 1000
        time.sleep(0.4)
        pub = publico(m)
        say("«Ocultar pantalla» (tecla B): la ventana desaparece en %.0f ms | núcleo:" % ms, vista()["browser"]["place"], "| alumnos:", json.dumps(pub and pub["stage"], ensure_ascii=False))
        check("tecla B con el núcleo: la página se oculta enseguida y los alumnos ven la pantalla neutra", ms < 500 and vista()["browser"]["place"] == "hidden" and bool(pub) and pub["stage"]["type"] != "web_page", "%.0f ms" % ms)
        api("classroom.blank")
        ok = wait(lambda: cmd("geom")["visible"] and cmd("geom")["fullscreen"], 4)
        check("al quitar B vuelve al proyector", bool(ok) and vista()["browser"]["place"] == "projected")

        api("browser.command", action="scroll", value=0.85)
        y = wait(lambda: js("window.scrollY") > 0.7 * js("innerHeight"), 4)
        say("«Bajar»: posición", js("window.scrollY"), "de una ventana de", js("innerHeight"), "(el núcleo abre las páginas con la letra a", vista()["browser"]["zoom"], ")")
        check("«Bajar» de Mi pantalla llega a la página (y el tamaño de letra del núcleo ya estaba puesto)", bool(y) and abs(js("innerHeight") - H / vista()["browser"]["zoom"]) < 6, js("window.scrollY"))
        z0 = vista()["browser"]["zoom"]
        z = api("browser.command", action="zoom", value=1)
        ok = wait(lambda: abs(js("innerWidth") - W / z) < 6, 4)
        say("«Letra +»:", z0, "→", z, "| ancho de la página:", js("innerWidth"))
        check("«Letra +» agranda la página", z > z0 and bool(ok), js("innerWidth"))

        # El presentador, con el foco dentro de la página proyectada: pasa al punto siguiente.
        m = sucesos()
        sh(f"xdotool mousemove {PX + 800} {PY + 600} click 1")
        time.sleep(0.5)
        sh("xdotool key Next")
        gone = wait(lambda: not cmd("geom")["exists"], 5)
        s = vista()
        pub = publico(m)
        say("AvPág dentro de la página → punto:", s["session"]["stopIndex"], "| ventana:", cmd("geom")["exists"], "| alumnos:", json.dumps(pub and pub["stage"], ensure_ascii=False))
        check("AvPág dentro de la página: el núcleo pasa de punto y la página se cierra", bool(gone) and s["session"]["stopIndex"] == 1 and s["browser"] is None and avisos(m, "closed") == [], s["session"]["stopIndex"])
        cmd("focus", label="main")

        # «Reproducir» con la página cerrada: el núcleo pide la página y, acto seguido, reproducir.
        m = sucesos()
        api("classroom.show")
        api("classroom.video", action="play")
        b = wait(lambda: (lambda b: b and b["video"] and not b["video"]["paused"] and b["video"]["t"] > 0.5 and b)(vista()["browser"]), 12)
        g, e = cmd("geom"), estado()
        say("«Reproducir» → núcleo:", json.dumps({k: b[k] for k in ("place", "kind", "cinema", "video", "noVideoYet")}) if b else vista()["browser"], "| página:", json.dumps(e and {k: e[k] for k in ("sound", "cinema", "played")}))
        check("«Reproducir» de un solo clic: se abre proyectado, en «solo el video», y suena", bool(b) and b["place"] == "projected" and b["cinema"] and not b["video"]["muted"] and g["fullscreen"] and e["cinema"] and not b["noVideoYet"], b and b["video"])
        t1 = vista()["browser"]["video"]["t"]
        time.sleep(2.2)
        t2 = vista()["browser"]["video"]["t"]
        check("Mi pantalla ve avanzar el tiempo del video", t2 > t1 + 1, [t1, t2])
        api("classroom.video", action="pause")
        ok = wait(lambda: vista()["browser"]["video"]["paused"] and estado()["video"]["paused"], 4)
        check("«Pausar» llega al video", bool(ok))
        fallos = avisos(m, "failed")
        api("classroom.end")
        gone = wait(lambda: not cmd("geom")["exists"], 5)
        check("al terminar la clase la página se cierra, sin fallos por el camino", bool(gone) and vista()["browser"] is None and fallos == [], fallos)

    say("\n== 17. El profesor cierra Mi pantalla con una página abierta ==")
    if ip:
        api("projection.close")
        time.sleep(0.5)
    quiero("projected", SITE + "/larga.html", nueva=True)
    cargada("PAGINA LARGA")
    time.sleep(0.8)
    cmd("close_main")
    try:
        app.wait(8)
    except Exception:
        pass
    say("ventanas que quedan:", len(ventanas()), "| código de salida:", app.poll())
    check("no queda ninguna ventana y el proceso termina", app.poll() is not None and len(ventanas()) == 0, app.poll())
except Exception as e:
    import traceback
    say("\nERROR DE LA PRUEBA:", repr(e))
    say(traceback.format_exc())
    fallas.append("la prueba se interrumpió")
finally:
    if fallas:
        cola_del_registro()
    say("\nRESULTADO:", f"TODO PASA ({total} comprobaciones)" if not fallas else f"{len(fallas)} FALLAS de {total}: {fallas}")
    try:
        if app.poll() is None:
            cmd("quit")
    except Exception:
        pass
    time.sleep(0.5)
    for p in reversed(procs):
        try:
            p.terminate()
        except Exception:
            pass
sys.exit(1 if fallas else 0)
