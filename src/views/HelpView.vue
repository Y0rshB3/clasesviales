<script setup lang="ts">
import { computed } from 'vue'
import { GraduationCap } from 'lucide-vue-next'
import UpdateCard from '@/components/UpdateCard.vue'
import SuggestionsCard from '@/components/SuggestionsCard.vue'
import { useDemo } from '@/composables/useDemo'
import { useUi } from '@/stores/ui'

const props = defineProps<{ topic?: string }>()
const demo = useDemo()
const ui = useUi()

const guides = [
  {
    id: 'proyector',
    title: 'Conectar el proyector',
    steps: [
      'Conecte el cable HDMI (o el adaptador) del proyector al computador.',
      'Pulse las teclas Windows + P y elija «Extender». No use «Duplicar»: los alumnos verían también Mi pantalla.',
      'En Aula Digital pulse «Iniciar clase» y elija la pantalla del proyector. La pantalla de alumnos empieza en espera.',
      'Pulse «Mostrar» o la flecha derecha para empezar. La tecla B oculta todo al instante.',
      'Si se desconecta el cable, la clase sigue en Mi pantalla. Al reconectarlo, pulse «Volver a proyectar».',
      '¿Cuál es cuál? En Ajustes → Proyector póngale nombre a cada pantalla (por ejemplo, «Proyector del aula») y use «Probar aquí»: muestra ese nombre en grande.',
      'Si arrastra la ventana de Aula Digital a otra pantalla, Ajustes se actualiza solo y la pantalla de alumnos pasa a la otra.',
    ],
  },
  {
    id: 'celulares',
    title: 'Preguntas con celular',
    steps: [
      'El computador y los celulares deben estar conectados al MISMO WiFi. No hace falta Internet.',
      'Antes de la primera clase, use Ajustes → «Probar con mi celular».',
      'Si el celular no conecta: muchas redes de instituciones o «de invitados» bloquean la comunicación entre equipos. La solución más segura es un router WiFi propio y económico (no necesita Internet).',
      'La primera vez, Windows preguntará si permite el acceso a la red: marque «Redes privadas» y pulse «Permitir».',
      'Si un celular dice «sin Internet», que elija «Mantener conexión» o apague un momento los datos móviles.',
      'En clase: «Activar» → el proyector muestra el código QR → los alumnos escanean y escriben su nombre → «Enviar a los celulares».',
      'Los nombres solo los ve usted. El proyector muestra únicamente totales.',
    ],
  },
  {
    id: 'videoconferencia',
    title: 'Compartir por Teams, Zoom o Meet',
    steps: [
      'Comparta solo la ventana «Aula Digital · Pantalla de alumnos», nunca el escritorio completo.',
      'Compartir el escritorio puede mostrar notificaciones, otras ventanas o Mi pantalla.',
      'Aula Digital no controla lo que comparten otros programas: revise antes de empezar qué ventana está compartiendo.',
    ],
  },
  {
    id: 'powerpoint',
    title: 'Usar una presentación de PowerPoint',
    steps: [
      'Arrastre el archivo .pptx a la clase o a Materiales (o use «Agregar archivos»). Se convierte solo a PDF.',
      'Para convertirla, Aula Digital usa Microsoft PowerPoint o LibreOffice (gratuito) si están instalados en el equipo. Puede comprobarlo en Ajustes → Presentaciones de PowerPoint.',
      'Las animaciones, transiciones y videos incrustados no se conservan: agregue los videos aparte en la misma parte de la clase.',
      'Si no tiene ninguno de los dos programas: en PowerPoint use Archivo → Exportar → Crear documento PDF y agregue ese PDF.',
      'Puede usar la misma presentación en varias partes indicando el rango de páginas.',
    ],
  },
  {
    id: 'temas',
    title: 'Ordenar los materiales por tema',
    steps: [
      'En Materiales, pulse «Poner tema» debajo de un material, escriba el tema (por ejemplo, «Señales» o «Técnica 1») y pulse Enter. Puede poner varios.',
      'Toque un tema en la fila «Temas» para ver solo esos materiales. «Todos los temas» vuelve a mostrar todo.',
      'Con un tema elegido, lo que agregue (archivos, enlaces o diapositivas) queda en ese tema.',
      'El buscador también encuentra por tema, sin importar mayúsculas ni tildes. Al armar una clase, en «Material» también puede elegir el tema.',
    ],
  },
  {
    id: 'diapositivas',
    title: 'Crear diapositivas en Aula Digital (o traer su PowerPoint)',
    steps: [
      'En el editor de la clase, pulse «Diapositivas» en la parte donde las quiere usar (o en Materiales → «Crear diapositivas»).',
      'Elija un diseño para cada diapositiva: Portada, Título y viñetas, Imagen y texto, Idea clave o Comparar.',
      'Escriba una idea por línea para las viñetas. La vista previa muestra exactamente lo que verán los alumnos.',
      'Las notas privadas de cada diapositiva solo aparecen en Mi pantalla durante la clase.',
      'Elija el estilo (Azul, Claro u Oscuro). Todo se guarda solo.',
      'Con el Asistente IA puede pedir un borrador de diapositivas sobre un tema y luego corregirlo.',
      '«Importar PowerPoint o PDF» trae sus páginas al editor. Cada forma dice si conserva su diseño o lo cambia. «Igual que el original» conserva su diseño.',
      'En un PowerPoint (.pptx), toque un texto de la diapositiva y escriba ahí mismo: el fondo, las imágenes y los colores no cambian. «Restaurar» vuelve al original.',
      '«Mejorar con IA» en una página de PowerPoint reescribe los textos en su lugar, sin cambiar el diseño. Usted decide si los usa.',
      '«Descargar como PowerPoint» guarda su archivo con los textos cambiados, para seguir en PowerPoint o LibreOffice Impress.',
    ],
  },
  {
    id: 'normativa',
    title: 'Normativa: artículos vigentes e infracciones',
    steps: [
      'Traiga el texto vigente (consolidado) desde la página o el PDF oficial con «Traer artículos». Transiteca y otros servicios de suscripción no se copian.',
      'Cada artículo muestra cómo se actualizó («modificado por…», con la ley y la fecha), sus numerales en bloques y sus parágrafos. Las notas de vigencia y el texto anterior no se mezclan.',
      'Toque el corazón para guardar favoritos y use «Solo favoritos». «Expandir» abre todos los artículos.',
      'En Infracciones escriba los valores oficiales del año (UVB y salario mínimo diario): las multas se calculan en pesos. Aula Digital no inventa esos valores.',
    ],
  },
  {
    id: 'ia',
    title: 'Asistente IA gratis',
    steps: [
      'La IA es opcional: toda la aplicación funciona sin ella. Sirve para proponer preguntas, diapositivas, planes de clase y resúmenes, que usted siempre revisa.',
      'Opción 1, Ollama (gratis, en este equipo, sin Internet): en Ajustes → Asistente IA elija «Local (Ollama)», pulse «Descargar Ollama», instálelo y siga los pasos que aparecen allí.',
      'Opción 2, Gemini (gratis, por Internet): en Ajustes → Asistente IA elija «En línea (Gemini)», lea el aviso y pulse «Abrir Google AI Studio».',
      'En Google AI Studio entre con su cuenta de Gmail y pulse «Crear clave de API» («Create API key»). Copie la clave (suele empezar con «AIza»).',
      'Vuelva a Ajustes, pegue la clave, pulse «Guardar clave» y después «Probar conexión». La clave se guarda en el Administrador de credenciales de Windows.',
      'No envíe datos personales de alumnos a la IA en línea, y no comparta su clave con nadie.',
    ],
  },
  {
    id: 'videos',
    title: 'Videos que no se reproducen',
    steps: [
      'Aula Digital reproduce videos MP4 (H.264). Algunos formatos como AVI, MKV o WMV no funcionan.',
      'Conviértalos a MP4 con un programa gratuito como HandBrake (perfil «Fast 1080p30»).',
      'Los videos de YouTube y Vimeo (y los enlaces a archivos .mp4 o .webm) se agregan con «Agregar enlace» en Materiales y se ven dentro de Aula Digital, en el proyector: se controlan desde Mi pantalla como cualquier video. Necesitan Internet.',
      'Si se equivocó de enlace, pulse el lápiz del enlace en Materiales: puede cambiar el nombre y la dirección. Las clases que lo usan toman el cambio solas.',
      'Otras páginas (por ejemplo, Facebook) se abren en el navegador. Si tiene permiso para descargar el video, es más seguro agregarlo como archivo MP4.',
    ],
  },
  {
    id: 'copias',
    title: 'Copias de seguridad',
    steps: [
      'Ajustes → «Crear copia de seguridad» guarda todo en un archivo .zip (por ejemplo, en una memoria USB).',
      'Para pasar a otro computador: instale Aula Digital y use «Restaurar una copia».',
      'Además, cada vez que cierra la aplicación se guarda una copia automática de los datos.',
    ],
  },
]

const list = computed(() => (props.topic ? guides.filter((g) => g.id === props.topic) : guides))
/** «Ayuda → Sugerencias» muestra solo el buzón de sugerencias. */
const onlySuggestions = computed(() => props.topic === 'sugerencias')
</script>

<template>
  <div class="page" data-testid="help" style="max-width: 900px">
    <div class="page-head">
      <h1>Ayuda</h1>
      <span class="spacer" />
      <RouterLink v-if="topic" to="/ayuda" class="btn">Todas las guías</RouterLink>
    </div>
    <div class="chips">
      <RouterLink v-for="g in guides" :key="g.id" :to="`/ayuda/${g.id}`" class="chip" style="display: inline-flex; align-items: center; text-decoration: none" :aria-pressed="topic === g.id">{{ g.title }}</RouterLink>
      <RouterLink to="/ayuda/sugerencias" class="chip" style="display: inline-flex; align-items: center; text-decoration: none" :aria-pressed="onlySuggestions">Sugerencias</RouterLink>
    </div>
    <SuggestionsCard v-if="onlySuggestions" />
    <UpdateCard v-if="!topic" />
    <section v-if="!topic" class="card row" style="align-items: center" data-testid="help-demo">
      <GraduationCap :size="32" color="var(--blue)" style="flex: 0 0 auto" />
      <div class="spacer col" style="gap: 2px">
        <h2>Demostración</h2>
        <p v-if="!ui.demoActive" class="muted">
          Vea la aplicación funcionando con clases, preguntas y resultados de ejemplo. Sus clases no se tocan y, al salir, la demostración se borra.
        </p>
        <p v-else class="muted">Está viendo la demostración. Al salir, todo lo de la demostración se borra.</p>
      </div>
      <button v-if="!ui.demoActive" class="btn btn-primary" :disabled="demo.busy.value" @click="demo.start()">Ver la demostración</button>
      <button v-else class="btn" @click="ui.demoDialog = 'stop'">Salir de la demostración</button>
    </section>
    <SuggestionsCard v-if="!topic" />
    <section v-for="g in list" :key="g.id" class="card col">
      <h2>{{ g.title }}</h2>
      <ol style="line-height: 1.8; margin: 0; padding-left: 22px">
        <li v-for="(s, i) in g.steps" :key="i">{{ s }}</li>
      </ol>
    </section>
    <section v-if="!onlySuggestions" class="card col">
      <h2>Atajos de teclado en clase</h2>
      <table class="table">
        <tbody>
          <tr><td><span class="kbd">→</span> <span class="kbd">AvPág</span></td><td>Siguiente diapositiva o punto</td></tr>
          <tr><td><span class="kbd">←</span> <span class="kbd">RePág</span></td><td>Anterior</td></tr>
          <tr><td><span class="kbd">B</span> <span class="kbd">.</span></td><td>Ocultar / mostrar la pantalla de alumnos</td></tr>
          <tr><td><span class="kbd">Espacio</span></td><td>Reproducir o pausar el video</td></tr>
        </tbody>
      </table>
      <p class="hint">Funcionan también con la mayoría de presentadores inalámbricos (clickers).</p>
    </section>
  </div>
</template>
