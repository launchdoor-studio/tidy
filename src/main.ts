import '@fontsource-variable/onest'
import { createApp } from 'vue'
import App from './App.vue'
import Companion from './Companion.vue'
import { installSprings } from './lib/drag'
import { applyTheme } from './lib/theme'
import './style.css'

applyTheme()
installSprings()
const companion = location.hash === '#companion'
document.documentElement.classList.toggle('companion', companion)
document.documentElement.classList.toggle('mac', navigator.userAgent.includes('Mac'))
createApp(companion ? Companion : App).mount('#app')
