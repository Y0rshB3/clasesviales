import { createRouter, createWebHashHistory } from 'vue-router'

// Las rutas cargan sus vistas al abrirlas: el arranque es más rápido.
export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'home', component: () => import('./views/HomeView.vue') },
    { path: '/bienvenida', name: 'welcome', component: () => import('./views/WelcomeView.vue'), meta: { bare: true } },
    { path: '/clases', name: 'classes', component: () => import('./views/ClassesView.vue') },
    { path: '/clases/:id', name: 'class-editor', component: () => import('./views/ClassEditorView.vue'), props: true },
    { path: '/materiales', name: 'library', component: () => import('./views/LibraryView.vue') },
    { path: '/diapositivas/:id', name: 'slides', component: () => import('./views/SlidesEditorView.vue'), props: true, meta: { bare: true } },
    { path: '/preguntas', name: 'questions', component: () => import('./views/QuestionsView.vue') },
    { path: '/normativa', name: 'legislation', component: () => import('./views/LegislationView.vue') },
    { path: '/dictadas', name: 'sessions', component: () => import('./views/SessionsView.vue') },
    { path: '/asistente', name: 'assistant', component: () => import('./views/AssistantView.vue') },
    { path: '/ajustes', name: 'settings', component: () => import('./views/SettingsView.vue') },
    { path: '/ayuda/:topic?', name: 'help', component: () => import('./views/HelpView.vue'), props: true },
    { path: '/en-clase', name: 'classroom', component: () => import('./views/ClassroomView.vue'), meta: { bare: true } },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})
