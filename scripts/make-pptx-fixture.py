"""Genera tests/fixtures/Tarjeta con diseño.pptx: un PowerPoint con diseño (fondos,
imagen, textos de colores, girado, agrupado, una diapositiva oculta) para probar
que Aula Digital edita sus textos sin perder el diseño. Contenido inventado.

Uso: python3 scripts/make-pptx-fixture.py
"""
from pathlib import Path

from pptx import Presentation
from pptx.dml.color import RGBColor
from pptx.enum.shapes import MSO_SHAPE
from pptx.enum.text import MSO_ANCHOR, PP_ALIGN
from pptx.util import Emu, Pt

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "tests/fixtures/Tarjeta con diseño.pptx"
PARE = ROOT / "crates/aula-core/demo/pare.png"


def fill(shape, rgb):
    shape.fill.solid()
    shape.fill.fore_color.rgb = RGBColor.from_string(rgb)
    shape.line.fill.background()


def text_box(slide, x, y, w, h, text, size, rgb, bold=False, align=PP_ALIGN.LEFT, anchor=MSO_ANCHOR.TOP, font="DejaVu Sans"):
    tb = slide.shapes.add_textbox(Emu(x), Emu(y), Emu(w), Emu(h))
    tf = tb.text_frame
    tf.word_wrap = True
    tf.vertical_anchor = anchor
    for i, line in enumerate(text.split("\n")):
        p = tf.paragraphs[0] if i == 0 else tf.add_paragraph()
        p.alignment = align
        r = p.add_run()
        r.text = line
        r.font.size = Pt(size)
        r.font.bold = bold
        r.font.name = font
        r.font.color.rgb = RGBColor.from_string(rgb)
    return tb


prs = Presentation()
prs.slide_width = Emu(12192000)
prs.slide_height = Emu(6858000)
W, H = prs.slide_width, prs.slide_height
blank = prs.slide_layouts[6]

# 1. Portada con diseño: fondo amarillo, círculo, imagen, título girado y un grupo.
s = prs.slides.add_slide(blank)
fill(s.shapes.add_shape(MSO_SHAPE.RECTANGLE, 0, 0, W, H), "FDF2B3")
fill(s.shapes.add_shape(MSO_SHAPE.OVAL, Emu(-900000), Emu(600000), Emu(6200000), Emu(6200000)), "BAE6FD")
s.shapes.add_picture(str(PARE), Emu(700000), Emu(1500000), height=Emu(3800000))
title = text_box(s, 5600000, 1300000, 6000000, 1500000, "SEÑAL DE PARE", 54, "C8102E", bold=True)
title.rotation = -4
text_box(s, 5600000, 3000000, 5800000, 1200000, "Deténgase por completo\nantes de la línea", 24, "334155")
grp = s.shapes.add_group_shape()
fill(grp.shapes.add_shape(MSO_SHAPE.ROUNDED_RECTANGLE, Emu(5600000), Emu(4700000), Emu(3000000), Emu(700000)), "1D4ED8")
text_box(grp, 5600000, 4700000, 3000000, 700000, "Clase 3 · Señales", 20, "FFFFFF", bold=True, align=PP_ALIGN.CENTER, anchor=MSO_ANCHOR.MIDDLE)

# 2. Con los marcadores del diseño (título y contenido heredan posición del patrón).
s = prs.slides.add_slide(prs.slide_layouts[1])
s.shapes.title.text = "Qué hacer en un PARE"
body = s.placeholders[1].text_frame
body.text = "Detenerse por completo"
for line in ["Mirar a ambos lados", "Continuar solo si es seguro"]:
    body.add_paragraph().text = line

# 3. Oculta: no sale en el PDF, tampoco debe contar.
s = prs.slides.add_slide(blank)
text_box(s, 600000, 600000, 6000000, 1000000, "DIAPOSITIVA OCULTA", 40, "000000")
s._element.set("show", "0")

# 4. Fondo oscuro, texto centrado abajo y a la derecha.
s = prs.slides.add_slide(blank)
fill(s.shapes.add_shape(MSO_SHAPE.RECTANGLE, 0, 0, W, H), "0B1F4D")
fill(s.shapes.add_shape(MSO_SHAPE.ISOSCELES_TRIANGLE, Emu(8200000), Emu(900000), Emu(3000000), Emu(2600000)), "F59E0B")
text_box(s, 800000, 3600000, 10600000, 1400000, "¡Gracias por su atención!", 44, "FFFFFF", bold=True, align=PP_ALIGN.CENTER, anchor=MSO_ANCHOR.BOTTOM)
text_box(s, 6800000, 5400000, 4800000, 700000, "Escuela de conducción de ejemplo", 18, "FCD34D", align=PP_ALIGN.RIGHT)

prs.save(OUT)
print(f"Listo: {OUT}")
