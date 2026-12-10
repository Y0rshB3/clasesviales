# Carga inicial

Lo que hay en esta carpeta va **dentro del instalador** y se carga solo la primera vez que
se abre Aula Digital (ver ADR-30 en `docs/DECISIONES_TECNICAS.md`).

| Archivo | Qué es |
|---|---|
| `Manual_de_referencia_conduccion_de_vehiculos.pdf` | «Manual de referencia para la conducción de vehículos», Ministerio de Transporte y Agencia Nacional de Seguridad Vial (ANSV), Bogotá, 2026. **Copia exacta** del PDF oficial: no se le cambió nada. |
| `carga-inicial.json` | Cómo se llama, quién lo publica y la nota que queda en la fuente. |

Huella del PDF (SHA-256), para comprobar que sigue siendo el original:

```
d9f233ac9b39286504ea50b155b9c9a998bb01e4bf162bb63561775124623ed5
```

## Qué hace la aplicación con él

- Lo copia a **Materiales** y lo separa por las secciones y los temas de su índice en
  **Normativa**, como guía de estudio «pendiente de validación».
- No cambia el documento ni su texto (solo quita los números de página y los números
  sueltos de las listas al separar las secciones). El PDF de Materiales es el mismo archivo.
- Dice de quién es y aclara que no reemplaza la norma.

## Derechos

El manual es de la Agencia Nacional de Seguridad Vial («@Agencia Nacional de Seguridad
Vial», 2026). El propio manual, al hablar de los recursos educativos de la ANSV, pide tres
cosas: no usarlos con fines comerciales, no alterarlos y no integrarlos en obras derivadas.
Por eso aquí va la copia exacta, con su autor a la vista.

**Antes de vender Aula Digital o de publicar el instalador para que cualquiera lo descargue,
pida a la ANSV autorización por escrito** para distribuir el manual con la aplicación. Si no
la tiene, quite el manual (abajo): la aplicación funciona igual y el profesor trae su copia
del PDF con «Traer artículos → Desde un PDF».

## Cambiarlo por una edición nueva

1. Reemplace el PDF por el nuevo (descargado de la página oficial) y, si cambia el nombre
   del archivo, escríbalo en `carga-inicial.json`.
2. Actualice la nota (`notes`) con el año de la edición y la huella de arriba
   (`sha256sum archivo.pdf`).
3. Publique una versión nueva. En los equipos que ya tenían el manual **no** se cambia solo:
   el profesor lo actualiza con «Traer artículos → Usar el manual que viene con Aula Digital»
   (no se duplica: se actualiza lo que cambió).

## Quitarlo

Borre el PDF y deje `carga-inicial.json` así: `{}`. La aplicación ya no carga nada sola.
