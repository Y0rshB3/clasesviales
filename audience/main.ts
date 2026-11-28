// Pantalla de alumnos: paquete mínimo. No importa nada de src/ (Mi pantalla).
import { createApp } from 'vue'
import AudienceApp from './AudienceApp.vue'
import '../shared/styles/stage.css'
import './audience.css'

createApp(AudienceApp).mount('#audience')
