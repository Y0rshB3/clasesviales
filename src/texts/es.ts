// Vocabulario de la interfaz (Plan maestro, sección 3).
// Aquí viven los términos y textos que se repiten; ningún término técnico
// se muestra al profesor.
import type { BlockKind, QuestionKind, QuestionStatus, ResourceKind, SlideLayout, SlideTheme, ValidationStatus } from '@shared/types'

export const t = {
  app: 'Aula Digital',
  appLong: 'Aula Digital del Profesor',
  nav: {
    home: 'Inicio',
    classes: 'Mis clases',
    library: 'Materiales',
    questions: 'Preguntas',
    legislation: 'Normativa',
    history: 'Clases dictadas',
    assistant: 'Asistente IA',
    settings: 'Ajustes',
    help: 'Ayuda',
    demo: 'Demostración',
    demoExit: 'Salir de la demostración',
  },
  myScreen: 'Mi pantalla',
  studentScreen: 'Pantalla de alumnos',
  hide: 'Ocultar pantalla',
  show: 'Mostrar',
  phones: 'Preguntas con celular',
  classCode: 'Código de la clase',
  addFiles: 'Agregar archivos',
  backup: 'Copia de seguridad',
  startClass: 'Iniciar clase',
  rehearse: 'Ensayar',
  endClass: 'Terminar clase',
  undo: 'Deshacer',
  saved: 'Guardado',
  dropHere: 'Suelte los archivos para agregarlos',
}

export const blockKinds: Record<BlockKind, string> = {
  intro: 'Bienvenida / repaso',
  content: 'Tema',
  video: 'Video',
  break: 'Pausa',
  quiz: 'Preguntas',
  closing: 'Cierre',
  free: 'Otro',
}

export const resourceKinds: Record<ResourceKind, string> = {
  pdf: 'Presentación',
  video: 'Video',
  image: 'Imagen',
  link: 'Enlace en línea',
  slides: 'Diapositivas',
}

export const questionKinds: Record<QuestionKind, string> = {
  single: 'Opción múltiple',
  true_false: 'Verdadero / Falso',
  poll: 'Encuesta (sin respuesta correcta)',
}

export const questionStatuses: Record<QuestionStatus, string> = {
  draft: 'Borrador',
  approved: 'Aprobada',
  inactive: 'Desactivada',
}

export const validationStatuses: Record<ValidationStatus, string> = {
  pending: 'Pendiente de validación',
  validated: 'Validada',
}

export const fileFilters = {
  materials: [
    {
      name: 'Presentaciones, PowerPoint, videos e imágenes',
      extensions: ['pdf', 'pptx', 'ppt', 'ppsx', 'pps', 'odp', 'mp4', 'm4v', 'webm', 'mov', 'jpg', 'jpeg', 'png', 'gif', 'webp'],
    },
  ],
  presentations: [{ name: 'PowerPoint o PDF', extensions: ['pptx', 'ppt', 'ppsx', 'pps', 'odp', 'pdf'] }],
  csv: [{ name: 'Excel (CSV)', extensions: ['csv', 'txt'] }],
  backup: [{ name: 'Copia de Aula Digital', extensions: ['zip'] }],
  images: [{ name: 'Imágenes', extensions: ['jpg', 'jpeg', 'png', 'gif', 'webp'] }],
  text: [{ name: 'Texto', extensions: ['txt'] }],
}

export function greeting(d = new Date()): string {
  const h = d.getHours()
  return h < 12 ? 'Buenos días' : h < 19 ? 'Buenas tardes' : 'Buenas noches'
}

export const slideLayouts: Record<SlideLayout, { label: string; hint: string }> = {
  title: { label: 'Portada', hint: 'Título grande y subtítulo' },
  bullets: { label: 'Título y viñetas', hint: 'Una idea por línea' },
  image_text: { label: 'Imagen y texto', hint: 'Una imagen de sus materiales y viñetas' },
  big_text: { label: 'Idea clave', hint: 'Una frase grande para recordar' },
  compare: { label: 'Comparar', hint: 'Dos columnas lado a lado' },
  page: { label: 'Página original', hint: 'Una página de su PowerPoint o PDF, tal cual' },
}

export const slideThemes: Record<SlideTheme, string> = {
  blue: 'Azul',
  light: 'Claro',
  dark: 'Oscuro',
}
